use reedline::{Completer, CompletionResult, Span as ReedSpan, Suggestion};
use shell_core::CompletionSpec;
use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

const GIT_SUBCOMMANDS: &[(&str, &str)] = &[
    ("clone", "Depoyu klonlar"),
    ("status", "Çalışma ağacı durumunu gösterir"),
    ("add", "Dosyaları sahneye ekler"),
    ("commit", "Değişiklikleri kaydeder"),
    ("push", "Değişiklikleri uzak depoya gönderir"),
    ("pull", "Uzak depodan değişiklikleri çeker"),
    ("fetch", "Uzak depo bilgilerini günceller"),
    ("branch", "Dalları listeler veya yönetir"),
    ("checkout", "Dal veya dosya değiştirir"),
    ("switch", "Dallar arasında geçiş yapar"),
    ("log", "Commit geçmişini gösterir"),
    ("diff", "Farkları gösterir"),
    ("merge", "Dalları birleştirir"),
    ("rebase", "Commit tabanını taşır"),
    ("stash", "Geçici değişiklikleri saklar"),
    ("summary", "Depo özetini tablo olarak gösterir"),
    ("remote", "Uzak depoları listeler"),
    ("tag", "Etiketleri listeler"),
    ("contributors", "Katkıda bulunanları listeler"),
];

const MATH_SUBCOMMANDS: &[(&str, &str)] = &[
    ("sum", "Sayıların toplamını hesaplar"),
    ("avg", "Sayıların ortalamasını hesaplar"),
    ("min", "En küçük değeri bulur"),
    ("max", "En büyük değeri bulur"),
    ("median", "Ortanca (medyan) değeri hesaplar"),
];

const GIT_COMMON_FLAGS: &[(&str, &str)] = &[
    ("--help", "Yardım mesajını gösterir"),
    ("--oneline", "Tek satırda özetler"),
    ("--stat", "İstatistikleri gösterir"),
    ("--cached", "Sahnedeki değişiklikleri kullanır"),
    ("--all", "Tümünü dahil eder"),
    ("--amend", "Son commit'i düzenler"),
    ("--branch", "Dal bilgisini gösterir"),
    ("--short", "Kısa biçimde gösterir"),
    ("--external", "Doğrudan sistem git'i çağırır"),
    ("-m", "Commit mesajı verir"),
    ("-a", "İzlenen tüm dosyaları ekler"),
    ("-p", "Parça parça seçer"),
];

const CARGO_SUBCOMMANDS: &[(&str, &str)] = &[
    ("build", "Projeyi derler"),
    ("run", "Projeyi derleyip çalıştırır"),
    ("test", "Birim ve entegrasyon testlerini çalıştırır"),
    ("check", "Derleme olmadan hata kontrolü yapar"),
    ("clean", "Derleme çıktılarını temizler"),
    ("clippy", "Kod kalitesi denetimi yapar"),
    ("fmt", "Kodu biçimlendirir"),
    ("add", "Bağımlılık ekler"),
    ("update", "Cargo.lock dosyasını günceller"),
    ("install", "İkili paketi kurar"),
];

const DOCKER_SUBCOMMANDS: &[(&str, &str)] = &[
    ("ps", "Çalışan konteynerleri listeler"),
    ("images", "Yerel imajları listeler"),
    ("run", "Yeni konteyner başlatır"),
    ("exec", "Çalışan konteynerde komut yürütür"),
    ("build", "Dockerfile'dan imaj üretir"),
    ("logs", "Konteyner günlüklerini gösterir"),
    ("stop", "Konteyneri durdurur"),
    ("rm", "Konteyneri siler"),
    ("compose", "Docker Compose işlemleri"),
];

const SYSTEMCTL_SUBCOMMANDS: &[(&str, &str)] = &[
    ("status", "Servis durumunu gösterir"),
    ("start", "Servisi başlatır"),
    ("stop", "Servisi durdurur"),
    ("restart", "Servisi yeniden başlatır"),
    ("enable", "Açılışta başlatmayı etkinleştirir"),
    ("disable", "Açılışta başlatmayı kapatır"),
    ("reload", "Yapılandırmayı yeniler"),
];

const SHELL_KEYWORDS: &[(&str, &str)] = &[
    ("let", "Değişken tanımlar"),
    ("mut", "Değiştirilebilir değişken belirteci"),
    ("def", "Kullanıcı fonksiyonu tanımlar"),
    ("alias", "Kısa komut takma adı tanımlar"),
    ("for", "Döngü başlatır"),
    ("in", "Döngü kaynağı belirteci"),
    ("while", "Koşullu döngü başlatır"),
    ("if", "Koşullu ifade başlatır"),
    ("else", "Alternatif blok"),
    ("true", "Mantıksal doğru"),
    ("false", "Mantıksal yanlış"),
    ("null", "Boş değer"),
];

fn make_suggestion(
    value: String,
    description: Option<String>,
    span: ReedSpan,
    append_whitespace: bool,
) -> Suggestion {
    Suggestion {
        value,
        display_override: None,
        description,
        style: None,
        extra: None,
        span,
        append_whitespace,
        match_indices: None,
    }
}

/// Returns a priority score if `query` matches `target` as a prefix (0),
/// substring (1), or fuzzy subsequence (2).
pub fn match_score(query: &str, target: &str) -> Option<u8> {
    if query.is_empty() {
        return Some(1);
    }
    let q = query.to_ascii_lowercase();
    let t = target.to_ascii_lowercase();
    if t.starts_with(&q) {
        return Some(0);
    }
    if t.contains(&q) {
        return Some(1);
    }
    let mut t_chars = t.chars();
    for qc in q.chars() {
        if !t_chars.any(|tc| tc == qc) {
            return None;
        }
    }
    Some(2)
}

/// Context-aware completer with fuzzy matching, `$var`/`$env.*` completion,
/// directory-only `cd`, dynamic Git branches, `cargo`/`docker`/`systemctl` subcommands,
/// `$PATH` executables, custom user completions, and filesystem paths.
pub struct NextshCompleter {
    builtin_commands: Vec<CompletionSpec>,
    path_commands: Vec<String>,
    variables: Vec<String>,
    custom_completions: HashMap<String, Vec<CompletionSpec>>,
}

impl NextshCompleter {
    pub fn new(builtin_commands: Vec<CompletionSpec>) -> Self {
        Self {
            builtin_commands,
            path_commands: scan_path_commands(),
            variables: Vec::new(),
            custom_completions: HashMap::new(),
        }
    }

    pub fn register_custom(&mut self, command: impl Into<String>, items: Vec<CompletionSpec>) {
        self.custom_completions.insert(command.into(), items);
    }

    pub fn set_variables(&mut self, vars: Vec<String>) {
        self.variables = vars;
    }

    pub fn suggest(&self, line: &str, pos: usize) -> Vec<Suggestion> {
        let clamped_pos = pos.min(line.len());
        let before = &line[..clamped_pos];

        let stage_offset = before
            .rfind(['|', ';'])
            .map(|idx| idx + 1)
            .unwrap_or(0);
        let stage = &before[stage_offset..];
        let trimmed_stage = stage.trim_start();

        let (word_start_in_stage, current_word) = match stage.rfind(char::is_whitespace) {
            Some(ws) => {
                let next = ws + stage[ws..].chars().next().map(char::len_utf8).unwrap_or(1);
                (next, &stage[next..])
            }
            None => (0, stage),
        };
        let span = ReedSpan::new(stage_offset + word_start_in_stage, clamped_pos);

        if current_word.starts_with('$') {
            return self.complete_variables(current_word, span);
        }

        let tokens: Vec<&str> = trimmed_stage.split_whitespace().collect();
        let at_command_position = tokens.is_empty()
            || (tokens.len() == 1 && !stage.ends_with(char::is_whitespace));

        if at_command_position {
            return self.complete_command_names(current_word, span);
        }

        let cmd = tokens[0];

        if cmd == "cd" {
            return complete_paths(current_word, span, true);
        }

        if let Some(custom) = self.custom_completions.get(cmd) {
            let mut scored = self.complete_items(current_word, span, custom, true);
            if !scored.is_empty() {
                return sort_and_extract(&mut scored);
            }
        }

        if cmd == "git" {
            if current_word.starts_with('-') {
                return self.complete_static(current_word, span, GIT_COMMON_FLAGS, true);
            }
            if tokens.len() == 1 || (tokens.len() == 2 && !stage.ends_with(char::is_whitespace)) {
                return self.complete_static(current_word, span, GIT_SUBCOMMANDS, true);
            }
            if matches!(tokens.get(1).copied(), Some("checkout" | "switch" | "merge" | "rebase" | "branch" | "tag")) {
                if let Ok(cwd) = std::env::current_dir() {
                    let mut scored: Vec<(u8, Suggestion)> = list_git_branches(&cwd)
                        .into_iter()
                        .filter_map(|b| {
                            let score = match_score(current_word, &b)?;
                            Some((score, make_suggestion(b, Some("git dalı".to_string()), span, true)))
                        })
                        .collect();
                    for tag in list_git_tags(&cwd) {
                        if let Some(score) = match_score(current_word, &tag) {
                            scored.push((score, make_suggestion(tag, Some("git etiketi".to_string()), span, true)));
                        }
                    }
                    if !scored.is_empty() {
                        return sort_and_extract(&mut scored);
                    }
                }
            }
        }

        if cmd == "math" && (tokens.len() == 1 || (tokens.len() == 2 && !stage.ends_with(char::is_whitespace))) {
            return self.complete_static(current_word, span, MATH_SUBCOMMANDS, true);
        }
        if cmd == "kill" {
            let pids = list_pids();
            if !pids.is_empty() {
                let mut scored: Vec<(u8, Suggestion)> = pids
                    .into_iter()
                    .filter_map(|pid| {
                        let score = match_score(current_word, &pid)?;
                        Some((score, make_suggestion(pid, Some("PID".to_string()), span, true)))
                    })
                    .collect();
                if !scored.is_empty() {
                    return sort_and_extract(&mut scored);
                }
            }
        }

        if cmd == "cargo" && (tokens.len() == 1 || (tokens.len() == 2 && !stage.ends_with(char::is_whitespace))) {
            return self.complete_static(current_word, span, CARGO_SUBCOMMANDS, true);
        }
        if cmd == "docker" && (tokens.len() == 1 || (tokens.len() == 2 && !stage.ends_with(char::is_whitespace))) {
            return self.complete_static(current_word, span, DOCKER_SUBCOMMANDS, true);
        }
        if cmd == "systemctl" && (tokens.len() == 1 || (tokens.len() == 2 && !stage.ends_with(char::is_whitespace))) {
            return self.complete_static(current_word, span, SYSTEMCTL_SUBCOMMANDS, true);
        }

        if matches!(cmd, "help" | "which") {
            let mut scored = self.complete_items(current_word, span, &self.builtin_commands, true);
            return sort_and_extract(&mut scored);
        }

        complete_paths(current_word, span, false)
    }

    fn complete_items(
        &self,
        query: &str,
        span: ReedSpan,
        items: &[CompletionSpec],
        append_whitespace: bool,
    ) -> Vec<(u8, Suggestion)> {
        items
            .iter()
            .filter_map(|item| {
                let score = match_score(query, &item.value)?;
                let desc = if item.description.is_empty() {
                    None
                } else {
                    Some(item.description.clone())
                };
                Some((score, make_suggestion(item.value.clone(), desc, span, append_whitespace)))
            })
            .collect()
    }

    fn complete_static(
        &self,
        query: &str,
        span: ReedSpan,
        items: &[(&str, &str)],
        append_whitespace: bool,
    ) -> Vec<Suggestion> {
        let mut scored: Vec<(u8, Suggestion)> = items
            .iter()
            .filter_map(|(val, desc)| {
                let score = match_score(query, val)?;
                Some((
                    score,
                    make_suggestion((*val).to_string(), Some((*desc).to_string()), span, append_whitespace),
                ))
            })
            .collect();
        sort_and_extract(&mut scored)
    }

    fn complete_variables(&self, word: &str, span: ReedSpan) -> Vec<Suggestion> {
        let query = word.strip_prefix('$').unwrap_or(word);
        let mut scored: Vec<(u8, Suggestion)> = Vec::new();

        for name in &self.variables {
            if let Some(score) = match_score(query, name) {
                scored.push((
                    score,
                    make_suggestion(format!("${}", name), Some("değişken".to_string()), span, true),
                ));
            }
        }
        if let Some(score) = match_score(query, "last_exit_code") {
            scored.push((
                score,
                make_suggestion("$last_exit_code".to_string(), Some("son çıkış kodu".to_string()), span, true),
            ));
        }
        if query.is_empty() || query.starts_with("env") {
            for (k, _) in std::env::vars() {
                let full = format!("env.{}", k);
                if let Some(score) = match_score(query, &full) {
                    scored.push((
                        score,
                        make_suggestion(format!("${}", full), Some("ortam değişkeni".to_string()), span, true),
                    ));
                }
            }
        }

        sort_and_extract(&mut scored)
    }

    fn complete_command_names(&self, prefix: &str, span: ReedSpan) -> Vec<Suggestion> {
        if prefix.starts_with('.') || prefix.starts_with('/') || prefix.starts_with('~') {
            return complete_paths(prefix, span, false);
        }

        let mut scored = self.complete_items(prefix, span, &self.builtin_commands, true);
        for (val, desc) in SHELL_KEYWORDS {
            if let Some(score) = match_score(prefix, val) {
                scored.push((
                    score,
                    make_suggestion((*val).to_string(), Some((*desc).to_string()), span, true),
                ));
            }
        }
        for cmd in self.custom_completions.keys() {
            if let Some(score) = match_score(prefix, cmd) {
                scored.push((
                    score,
                    make_suggestion(cmd.clone(), Some("özel komut tanımı".to_string()), span, true),
                ));
            }
        }
        for cmd in &self.path_commands {
            if let Some(score) = match_score(prefix, cmd) {
                scored.push((
                    score,
                    make_suggestion(cmd.clone(), Some("sistem komutu".to_string()), span, true),
                ));
            }
        }

        let out = sort_and_extract(&mut scored);
        if out.is_empty() {
            complete_paths(prefix, span, false)
        } else {
            out
        }
    }
}

impl Completer for NextshCompleter {
    fn complete(&mut self, line: &str, pos: usize) -> CompletionResult {
        CompletionResult::fresh(self.suggest(line, pos))
    }
}

fn sort_and_extract(scored: &mut Vec<(u8, Suggestion)>) -> Vec<Suggestion> {
    scored.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.value.cmp(&b.1.value)));
    let mut seen = BTreeSet::new();
    let mut out = Vec::with_capacity(scored.len());
    for (_, s) in scored.drain(..) {
        if seen.insert(s.value.clone()) {
            out.push(s);
        }
    }
    out
}

pub fn list_git_tags(start_dir: &Path) -> Vec<String> {
    let mut dir = Some(start_dir);
    while let Some(current) = dir {
        let tags = current.join(".git").join("refs").join("tags");
        if tags.is_dir() {
            let mut out = Vec::new();
            collect_branch_files(&tags, "", &mut out);
            out.sort();
            return out;
        }
        dir = current.parent();
    }
    Vec::new()
}

pub fn list_pids() -> Vec<String> {
    #[cfg(target_os = "linux")]
    {
        let Ok(entries) = fs::read_dir("/proc") else {
            return Vec::new();
        };
        let mut pids: Vec<String> = entries
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|name| !name.is_empty() && name.chars().all(|c| c.is_ascii_digit()))
            .collect();
        pids.sort();
        pids.truncate(64);
        pids
    }
    #[cfg(not(target_os = "linux"))]
    {
        Vec::new()
    }
}

pub fn list_git_branches(start_dir: &Path) -> Vec<String> {
    let mut dir = Some(start_dir);
    while let Some(current) = dir {
        let heads = current.join(".git").join("refs").join("heads");
        if heads.is_dir() {
            let mut branches = Vec::new();
            collect_branch_files(&heads, "", &mut branches);
            branches.sort();
            return branches;
        }
        dir = current.parent();
    }
    Vec::new()
}

fn collect_branch_files(dir: &Path, prefix: &str, out: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let full = if prefix.is_empty() {
            name
        } else {
            format!("{}/{}", prefix, name)
        };
        let path = entry.path();
        if path.is_dir() {
            collect_branch_files(&path, &full, out);
        } else {
            out.push(full);
        }
    }
}

pub fn scan_path_commands() -> Vec<String> {
    let mut commands = BTreeSet::new();
    let Some(path_var) = std::env::var_os("PATH") else {
        return Vec::new();
    };
    for dir in std::env::split_paths(&path_var) {
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if !meta.is_file() || !is_executable(&meta) {
                continue;
            }
            if let Ok(name) = entry.file_name().into_string() {
                commands.insert(name);
            }
        }
    }
    commands.into_iter().collect()
}

#[cfg(unix)]
fn is_executable(meta: &fs::Metadata) -> bool {
    meta.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
fn is_executable(_meta: &fs::Metadata) -> bool {
    true
}

pub fn complete_paths(prefix: &str, span: ReedSpan, dirs_only: bool) -> Vec<Suggestion> {
    let (expanded_prefix, display_prefix) = if let Some(rest) = prefix.strip_prefix("~/") {
        if let Some(home) = std::env::var_os("HOME") {
            let mut p = PathBuf::from(home);
            p.push(rest);
            (p.to_string_lossy().into_owned(), "~/")
        } else {
            (prefix.to_string(), "")
        }
    } else {
        (prefix.to_string(), "")
    };

    let (dir_path, file_prefix, raw_dir_prefix) = match expanded_prefix.rfind('/') {
        Some(idx) => {
            let dir = if idx == 0 { "/" } else { &expanded_prefix[..idx] };
            let raw_dir = if display_prefix == "~/" {
                let rel_idx = prefix.rfind('/').unwrap_or(0);
                &prefix[..=rel_idx]
            } else {
                &prefix[..=idx]
            };
            (Path::new(dir), &expanded_prefix[idx + 1..], raw_dir)
        }
        None => (Path::new("."), expanded_prefix.as_str(), ""),
    };

    let show_hidden = file_prefix.starts_with('.');
    let Ok(entries) = fs::read_dir(dir_path) else {
        return Vec::new();
    };

    let mut suggestions = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !show_hidden && name.starts_with('.') {
            continue;
        }
        if !name.starts_with(file_prefix) {
            continue;
        }
        let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
        if dirs_only && !is_dir {
            continue;
        }
        let suffix = if is_dir { "/" } else { "" };
        let value = format!("{}{}{}", raw_dir_prefix, name, suffix);
        suggestions.push(make_suggestion(
            value,
            Some(if is_dir { "dizin" } else { "dosya" }.to_string()),
            span,
            !is_dir,
        ));
    }
    suggestions.sort_by(|a, b| a.value.cmp(&b.value));
    suggestions
}

pub fn levenshtein(a: &str, b: &str) -> usize {
    let a_chars: Vec<char> = a.chars().collect();
    let b_chars: Vec<char> = b.chars().collect();
    let m = a_chars.len();
    let n = b_chars.len();
    if m == 0 {
        return n;
    }
    if n == 0 {
        return m;
    }
    let mut prev: Vec<usize> = (0..=n).collect();
    let mut curr = vec![0usize; n + 1];

    for i in 1..=m {
        curr[0] = i;
        for j in 1..=n {
            let cost = usize::from(a_chars[i - 1] != b_chars[j - 1]);
            curr[j] = (prev[j] + 1)
                .min(curr[j - 1] + 1)
                .min(prev[j - 1] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[n]
}

pub fn suggest_similar_command<'a>(input: &str, candidates: &'a [String]) -> Option<&'a str> {
    if input.len() < 2 {
        return None;
    }
    let max_dist = if input.len() <= 3 { 1 } else { 2 };
    let mut best: Option<(usize, &str)> = None;
    for candidate in candidates {
        if candidate == input {
            continue;
        }
        let dist = levenshtein(input, candidate);
        if dist <= max_dist {
            match best {
                Some((best_dist, _)) if dist >= best_dist => {}
                _ => best = Some((dist, candidate.as_str())),
            }
        }
    }
    best.map(|(_, s)| s)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_builtins() -> Vec<CompletionSpec> {
        vec![
            CompletionSpec { value: "help".to_string(), description: "Yardım".to_string() },
            CompletionSpec { value: "echo".to_string(), description: "Yazdır".to_string() },
            CompletionSpec { value: "lines".to_string(), description: "Satırlar".to_string() },
            CompletionSpec { value: "length".to_string(), description: "Uzunluk".to_string() },
        ]
    }

    #[test]
    fn fuzzy_matching_ranks_prefix_first() {
        assert_eq!(match_score("len", "length"), Some(0));
        assert_eq!(match_score("ngt", "length"), Some(1));
        assert_eq!(match_score("lth", "length"), Some(2));
        assert_eq!(match_score("xyz", "length"), None);
    }

    #[test]
    fn completes_variables_and_env() {
        let mut completer = NextshCompleter::new(sample_builtins());
        completer.set_variables(vec!["count".to_string(), "name".to_string()]);
        let res = completer.suggest("echo $co", 8);
        assert!(res.iter().any(|s| s.value == "$count"));
    }

    #[test]
    fn completes_cargo_and_git_subcommands() {
        let completer = NextshCompleter::new(sample_builtins());
        assert!(completer.suggest("cargo cl", 8).iter().any(|s| s.value == "clippy"));
        assert!(completer.suggest("git st", 6).iter().any(|s| s.value == "status"));
        assert!(completer.suggest("git sum", 7).iter().any(|s| s.value == "summary"));
        assert!(completer.suggest("math me", 7).iter().any(|s| s.value == "median"));
    }

    #[test]
    fn detects_typos_with_levenshtein() {
        let candidates = vec!["help".to_string(), "length".to_string(), "status".to_string()];
        assert_eq!(suggest_similar_command("hlep", &candidates), Some("help"));
        assert_eq!(suggest_similar_command("statu", &candidates), Some("status"));
        assert_eq!(suggest_similar_command("zzzzzz", &candidates), None);
    }
}
