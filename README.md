# nextsh

[![nextsh CI](https://github.com/novaplus72/nextsh/actions/workflows/ci.yml/badge.svg)](https://github.com/novaplus72/nextsh/actions/workflows/ci.yml)

A modern, modular Unix shell written in Rust that combines Fish Shell's smart terminal experience with Nushell's structured data and pipeline approach.

## Features

- **Smart Terminal (`shell-terminal`):** Real-time suggestions, fuzzy autocompletion, dynamic Git branches/tags and Linux PID completion, `Tab` menu, syntax highlighting, `Ctrl+R` history search, customizable prompt/RPROMPT with optional git dirty indicator (`show_git_status`), and built-in themes (`default`, `ocean`, `solar`, `high_contrast`, `light`).
- **Modern Command Language (`shell-lang`, `shell-core`):** `let`/`let mut`, `def` functions, `for`/`while`, `if/else`, `alias`, string interpolation (`"Hello $name"`), command substitution (`$(...)`), `try { ... } catch { ... }`, `&&` / `||` chaining, `>` / `>>` / `2>` / `2>>` / `2>&1` redirection, globbing (`*.rs`), `nextsh script.nsh` script execution, and background jobs (`&`, `jobs`, `fg`, `bg`).
- **Structured Data Pipeline (`shell-builtins`):** `open`, `save`, `from`/`to` (JSON, CSV, TOML), `where`, `sort`, `sort-by`, `select`, `group-by`, `uniq`, `reverse`, `count`, `skip`, `take`, `get`, `flatten`, `join`, `math` (`sum`, `avg`, `min`, `max`, `median`), `table`.
- **Built-in Tools:** `git` (`summary`, `status`, `log`, `stash`, `remote`, `tag`, `contributors`, `--external`), `z` (frecency directory jump), `stat`, `wc`, `wget`, `sysinfo`, `processes`, `kill`, `net`, `ping`, `dns`, `copy`, `move`, `find`, `search`, `zip`, `unzip`, `tar`, `mkdir`, `touch`, `date`, `sleep`, `cd -`.
- **Built-in Editor (`shell-editor` / `edit`):** Multi-buffer tabs (`Ctrl+T`, `Ctrl+W`, `Alt+Left`/`Alt+Right`), quick file open (`Ctrl+P`), syntax highlighting (Rust, Python, JS/TS, JSON, TOML, YAML, Shell, Markdown, C/C++, HTML, CSS), line numbers, incremental search (`Ctrl+F`), find & replace (`Ctrl+H`), Undo/Redo (`Ctrl+Z`/`Ctrl+Y`), internal clipboard (`Ctrl+C`/`Ctrl+X`/`Ctrl+V`), comment toggle (`Ctrl+/`), move line (`Alt+Up`/`Alt+Down`), go to line (`Ctrl+G`), duplicate line (`Ctrl+D`), document summary (`Ctrl+I`), auto-closing brackets/quotes with skip-over and pair backspace. Compatible with Linux, macOS, Windows, and WASI (`wasm32-wasip1`).
- **Plugin & Package Management (`shell-plugins`, `shell-pkg`):** Permission- and environment-isolated JSON-over-stdio IPC plugins with timeout and output limits, plus the `shellpkg` package manager.

## Project Structure

```text
nextsh/
├── crates/
│   ├── shell-pipeline/   # Value, PipelineData, table & error formatting
│   ├── shell-lang/       # Lexer, AST, parser
│   ├── shell-core/       # Evaluator, ExecutionContext, job control, core commands (incl. z, stat, wc)
│   ├── shell-builtins/   # Data (incl. math, sort), file, git, network, system, and archive tools
│   ├── shell-editor/     # Cross-platform & WASI-compatible multi-tab editor
│   ├── shell-config/     # config.toml, themes, profiles, init.nsh
│   ├── shell-plugins/    # IPC plugin system
│   ├── shell-pkg/        # shellpkg package manager
│   ├── shell-terminal/   # reedline 0.54-based terminal UI
│   └── shell-cli/        # `nextsh` executable binary
└── .github/workflows/ci.yml
```

## Installation and Usage

```bash
# Run tests
cargo test --workspace

# Start the interactive shell
cargo run -p shell-cli

# Run a single command or script
cargo run -p shell-cli -- -c 'open users.json | where age > 18 | sort-by name'
cargo run -p shell-cli -- script.nsh

# WASI editor build check
cargo check -p shell-editor --target wasm32-wasip1 --no-default-features
```

## Example Usage

```sh
open users.json | where age > 18 | sort-by name | save adults.csv
open sales.json | math avg amount
echo "Hello $(whoami)" > out.log 2>&1
z nextsh && git summary
```

## Security Notes

- There are no `unsafe` blocks in the codebase.
- IPC plugins run in a restricted environment via `env_clear()`, with a 15-second timeout and a 4 MiB output limit.
- Before `unzip` runs, `..` and absolute paths are rejected (Zip Slip protection).
- `open`, `edit`, `wc`, `source`, `search`, `config.toml`, and plugin manifests enforce regular-file checks and size limits.

## License

MIT OR Apache-2.0 — see the `LICENSE` file for details.

---

# nextsh (Türkçe)

[![nextsh CI](https://github.com/novaplus72/nextsh/actions/workflows/ci.yml/badge.svg)](https://github.com/novaplus72/nextsh/actions/workflows/ci.yml)

Rust ile geliştirilen; Fish Shell'in akıllı terminal deneyimini ve Nushell'in yapılandırılmış veri/pipeline yaklaşımını birleştiren modern, modüler Unix shell.

## Özellikler

- **Akıllı Terminal (`shell-terminal`):** Gerçek zamanlı öneriler, fuzzy otomatik tamamlama, dinamik Git dal/etiket ve Linux PID tamamlama, `Tab` menüsü, syntax highlighting, `Ctrl+R` geçmiş arama, özelleştirilebilir prompt/RPROMPT ve isteğe bağlı git değişiklik göstergesi (`show_git_status`), hazır temalar (`default`, `ocean`, `solar`, `high_contrast`, `light`).
- **Modern Komut Dili (`shell-lang`, `shell-core`):** `let`/`let mut`, `def` fonksiyonlar, `for`/`while`, `if/else`, `alias`, string interpolation (`"Merhaba $name"`), komut yerine koyma (`$(...)`), `try { ... } catch { ... }`, `&&` / `||` zincirleme, `>` / `>>` / `2>` / `2>>` / `2>&1` yönlendirme, globbing (`*.rs`), `nextsh dosya.nsh` betik çalıştırma ve arka plan işleri (`&`, `jobs`, `fg`, `bg`).
- **Yapılandırılmış Veri Pipeline'ı (`shell-builtins`):** `open`, `save`, `from`/`to` (JSON, CSV, TOML), `where`, `sort`, `sort-by`, `select`, `group-by`, `uniq`, `reverse`, `count`, `skip`, `take`, `get`, `flatten`, `join`, `math` (`sum`, `avg`, `min`, `max`, `median`), `table`.
- **Yerleşik Araçlar:** `git` (`summary`, `status`, `log`, `stash`, `remote`, `tag`, `contributors`, `--external`), `z` (akıllı dizin atlama), `stat`, `wc`, `wget`, `sysinfo`, `processes`, `kill`, `net`, `ping`, `dns`, `copy`, `move`, `find`, `search`, `zip`, `unzip`, `tar`, `mkdir`, `touch`, `date`, `sleep`, `cd -`.
- **Yerleşik Editör (`shell-editor` / `edit`):** Çoklu sekme (`Ctrl+T`, `Ctrl+W`, `Alt+Left`/`Alt+Right`), hızlı dosya açma (`Ctrl+P`), syntax highlighting (Rust, Python, JS/TS, JSON, TOML, YAML, Shell, Markdown, C/C++, HTML, CSS), satır numaraları, incremental search (`Ctrl+F`), bul & değiştir (`Ctrl+H`), Undo/Redo (`Ctrl+Z`/`Ctrl+Y`), dahili pano (`Ctrl+C`/`Ctrl+X`/`Ctrl+V`), yorum satırı aç/kapa (`Ctrl+/`), satır taşıma (`Alt+Up`/`Alt+Down`), satıra git (`Ctrl+G`), satır çoğalt (`Ctrl+D`), belge özeti (`Ctrl+I`), otomatik parantez/tırnak eşleme. Linux, macOS, Windows ve WASI (`wasm32-wasip1`) uyumlu.
- **Eklenti & Paket Yönetimi (`shell-plugins`, `shell-pkg`):** İzin ve ortam izolasyonlu JSON-over-stdio IPC eklentileri, zaman aşımı ve çıktı sınırı, `shellpkg` paket yöneticisi.

## Proje Yapısı

```text
nextsh/
├── crates/
│   ├── shell-pipeline/   # Value, PipelineData, tablo & hata biçimlendirme
│   ├── shell-lang/       # Lexer, AST, parser
│   ├── shell-core/       # Evaluator, ExecutionContext, job control, çekirdek komutlar (z, stat, wc)
│   ├── shell-builtins/   # Veri (math, sort), dosya, git, ağ, sistem, arşiv araçları
│   ├── shell-editor/     # Çapraz platform & WASI uyumlu çok sekmeli editör
│   ├── shell-config/     # config.toml, temalar, profiller, init.nsh
│   ├── shell-plugins/    # IPC eklenti sistemi
│   ├── shell-pkg/        # shellpkg paket yöneticisi
│   ├── shell-terminal/   # reedline 0.54 tabanlı terminal arayüzü
│   └── shell-cli/        # `nextsh` çalıştırılabilir dosyası
└── .github/workflows/ci.yml
```

## Kurulum ve Çalıştırma

```bash
# Testleri çalıştır
cargo test --workspace

# Etkileşimli shell'i başlat
cargo run -p shell-cli

# Tek komut veya betik çalıştır
cargo run -p shell-cli -- -c 'open users.json | where age > 18 | sort-by name'
cargo run -p shell-cli -- script.nsh

# WASI editör derleme kontrolü
cargo check -p shell-editor --target wasm32-wasip1 --no-default-features
```

## Örnek Kullanımlar

```sh
open users.json | where age > 18 | sort-by name | save adults.csv
open sales.json | math avg amount
echo "Merhaba $(whoami)" > out.log 2>&1
z nextsh && git summary
```

## Güvenlik Notları

- Kod tabanında `unsafe` blok bulunmamaktadır.
- IPC eklentileri `env_clear()` ile sınırlı ortamda, 15 sn zaman aşımı ve 4 MiB çıktı sınırı ile çalıştırılır.
- `unzip` öncesinde `..` ve mutlak yollar reddedilir (Zip Slip koruması).
- `open`, `edit`, `wc`, `source`, `search`, `config.toml` ve eklenti manifestleri düzenli dosya kontrolü ve boyut sınırı uygular.

## Lisans

MIT OR Apache-2.0 — ayrıntılar için `LICENSE` dosyasına bakın.
