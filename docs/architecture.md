# Mimari Kararlar (Aşama 1)

## 1. Cargo Workspace Ayrımı
Tek crate yerine `shell-pipeline`, `shell-lang`, `shell-core` ve `shell-cli` olarak bölünmüştür. İleride eklenecek `shell-terminal`, `shell-builtins`, `shell-plugins` ve `shell-pkg` bu çekirdek sözleşmelerin üzerine eklenir.

## 2. Çift Kanallı Pipeline (`PipelineData`)
- Yapılandırılmış veriler (`Value::List`, `Value::Record`, `Value::Int` vb.) yerleşik komutlar arasında kayıpsız aktarılır.
- Dış Unix komutlarıyla etkileşimde `ByteStream` kullanılır; otomatik dönüştürme yalnızca sınırda gerçekleşir.

## 3. Güvenli Dış Komut Çalıştırma
Dış komutlar `std::process::Command::new(program)` ve `cmd.arg(...)` ile doğrudan çalıştırılır; metin birleştirme (`sh -c`) kullanılmaz.

## 4. Ortak Araç Arayüzü
`shell_core::Command` trait'i her komutun `name`, `description`, `signature` ve `completions` bilgisini tek noktada sunmasını sağlar. `help` komutu bu kaydı dinamik olarak tablo biçiminde üretir.
