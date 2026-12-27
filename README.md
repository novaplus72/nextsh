# nextsh

Rust ile geliştirilen; Fish Shell'in akıllı terminal deneyimini ve Nushell'in yapılandırılmış veri/pipeline yaklaşımını birleştiren modern, modüler Unix shell.

## Özellikler

- **Akıllı Terminal (`shell-terminal`):** Gerçek zamanlı öneriler, fuzzy otomatik tamamlama, `Tab` menüsü, syntax highlighting, `Ctrl+R` geçmiş arama, özelleştirilebilir prompt/RPROMPT ve temalar (`default`, `ocean`, `solar`).
- **Modern Komut Dili (`shell-lang`, `shell-core`):** `let`/`let mut`, `def` fonksiyonlar, `for`/`while`, `if/else`, `alias`, string interpolation (`"Merhaba $name"`), `try { ... } catch { ... }`, `&&` / `||` zincirleme, `>` / `>>` yönlendirme, globbing (`*.rs`), `nextsh dosya.nsh` betik çalıştırma ve arka plan işleri (`&`, `jobs`, `fg`, `bg`).
- **Yapılandırılmış Veri Pipeline'ı (`shell-builtins`):** `open`, `save`, `from`/`to` (JSON, CSV, TOML), `where`, `sort-by`, `select`, `group-by`, `uniq`, `reverse`, `count`, `skip`, `take`, `get`, `flatten`, `join`, `table`.
- **Yerleşik Araçlar:** `git` (tablo çıktısı + `--external`), `wget`, `sysinfo`, `processes`, `kill`, `net`, `ping`, `dns`, `copy`, `move`, `find`, `search`, `zip`, `unzip`, `tar`, `mkdir`, `touch`, `date`, `sleep`, `cd -`.
- **Yerleşik Editör (`shell-editor` / `edit`):** Syntax highlighting (Rust, Python, JS/TS, JSON, TOML, YAML, Shell, Markdown, C/C++, HTML, CSS), satır numaraları, incremental search (`Ctrl+F`), bul & değiştir (`Ctrl+H`), Undo/Redo (`Ctrl+Z`/`Ctrl+Y`), dahili pano (`Ctrl+C`/`Ctrl+X`/`Ctrl+V`), satıra git (`Ctrl+G`), satır çoğalt (`Ctrl+D`), belge özeti (`Ctrl+I`), otomatik parantez/tırnak eşleme. Linux, macOS, Windows ve WASI (`wasm32-wasip1`) uyumlu.
- **Eklenti & Paket Yönetimi (`shell-plugins`, `shell-pkg`):** İzin ve ortam izolasyonlu JSON-over-stdio IPC eklentileri, zaman aşımı ve çıktı sınırı, `shellpkg` paket yöneticisi.

## Proje Yapısı

```text
nextsh/
├── crates/
│   ├── shell-pipeline/   # Value, PipelineData, tablo & hata biçimlendirme
│   ├── shell-lang/       # Lexer, AST, parser
│   ├── shell-core/       # Evaluator, ExecutionContext, job control, çekirdek komutlar
│   ├── shell-builtins/   # Veri, dosya, git, ağ, sistem, arşiv araçları
│   ├── shell-editor/     # Çapraz platform & WASI uyumlu yerleşik editör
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
echo "Merhaba $env.USER" >> log.txt
mkdir -p demo && touch demo/app.rs && edit demo/app.rs
```

## Güvenlik Notları

- Kod tabanında `unsafe` blok bulunmamaktadır.
- IPC eklentileri `env_clear()` ile sınırlı ortamda, 15 sn zaman aşımı ve 4 MiB çıktı sınırı ile çalıştırılır.
- `unzip` öncesinde `..` ve mutlak yollar reddedilir (Zip Slip koruması).
- `open`, `edit` ve `source` düzenli dosya kontrolü ve boyut sınırı uygular.

## Lisans

MIT OR Apache-2.0 — ayrıntılar için `LICENSE` dosyasına bakın.
