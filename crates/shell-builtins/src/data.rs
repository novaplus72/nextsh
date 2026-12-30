use shell_core::{Command, CompletionSpec, EvaluatedCall, ExecutionContext, Signature};
use shell_pipeline::{PipelineData, ShellError, Value};
use std::collections::BTreeMap;
use std::sync::Arc;

pub fn register(ctx: &mut ExecutionContext) {
    let cmds: Vec<Arc<dyn Command>> = vec![
        Arc::new(FromCmd),
        Arc::new(ToCmd),
        Arc::new(WhereCmd),
        Arc::new(SortByCmd),
        Arc::new(SelectCmd),
        Arc::new(TableCmd),
        Arc::new(OpenCmd),
        Arc::new(GroupByCmd),
        Arc::new(UniqCmd),
        Arc::new(ReverseCmd),
        Arc::new(CountCmd),
        Arc::new(SaveCmd),
        Arc::new(SkipCmd),
        Arc::new(TakeCmd),
        Arc::new(GetCmd),
        Arc::new(FlattenCmd),
        Arc::new(JoinCmd),
        Arc::new(SortCmd),
        Arc::new(MathCmd),
    ];
    for cmd in cmds {
        ctx.register_command(cmd);
    }
}

struct FromCmd;
impl Command for FromCmd {
    fn name(&self) -> &str {
        "from"
    }
    fn description(&self) -> &str {
        "Metin akışını yapılandırılmış veriye dönüştürür (json, csv, toml)"
    }
    fn signature(&self) -> Signature {
        Signature {
            usage: "from <json|csv|toml>".to_string(),
            flags: Vec::new(),
            accepts_pipeline_input: true,
        }
    }
    fn completions(&self) -> Vec<CompletionSpec> {
        vec![
            CompletionSpec { value: "json".to_string(), description: "JSON verisini ayrıştır".to_string() },
            CompletionSpec { value: "csv".to_string(), description: "CSV verisini ayrıştır".to_string() },
            CompletionSpec { value: "toml".to_string(), description: "TOML verisini ayrıştır".to_string() },
        ]
    }
    fn run(&self, _ctx: &mut ExecutionContext, call: &EvaluatedCall, input: PipelineData) -> Result<PipelineData, ShellError> {
        let format = call.arg_string(0).ok_or_else(|| {
            ShellError::new("FROM_MISSING_FORMAT", "Biçim belirtin: `json`, `csv` veya `toml`")
                .with_span(call.span)
        })?;
        let text = input.into_value().to_plain_string();
        let value = match format.as_str() {
            "json" => parse_json(&text)?,
            "csv" => parse_csv(&text)?,
            "toml" => parse_toml(&text)?,
            other => {
                return Err(ShellError::new(
                    "FROM_UNKNOWN_FORMAT",
                    format!("Desteklenmeyen biçim: `{}` (json, csv, toml)", other),
                )
                .with_span(call.span));
            }
        };
        Ok(PipelineData::Value(value))
    }
}

struct ToCmd;
impl Command for ToCmd {
    fn name(&self) -> &str {
        "to"
    }
    fn description(&self) -> &str {
        "Yapılandırılmış veriyi metin biçimine dönüştürür (json, csv, toml)"
    }
    fn signature(&self) -> Signature {
        Signature {
            usage: "to <json|csv|toml>".to_string(),
            flags: Vec::new(),
            accepts_pipeline_input: true,
        }
    }
    fn completions(&self) -> Vec<CompletionSpec> {
        vec![
            CompletionSpec { value: "json".to_string(), description: "JSON olarak serileştir".to_string() },
            CompletionSpec { value: "csv".to_string(), description: "CSV olarak serileştir".to_string() },
            CompletionSpec { value: "toml".to_string(), description: "TOML olarak serileştir".to_string() },
        ]
    }
    fn run(&self, _ctx: &mut ExecutionContext, call: &EvaluatedCall, input: PipelineData) -> Result<PipelineData, ShellError> {
        let format = call.arg_string(0).ok_or_else(|| {
            ShellError::new("TO_MISSING_FORMAT", "Biçim belirtin: `json`, `csv` veya `toml`")
                .with_span(call.span)
        })?;
        let value = input.into_value();
        let out = match format.as_str() {
            "json" => to_json(&value)?,
            "csv" => to_csv(&value)?,
            "toml" => to_toml(&value)?,
            other => {
                return Err(ShellError::new(
                    "TO_UNKNOWN_FORMAT",
                    format!("Desteklenmeyen biçim: `{}` (json, csv, toml)", other),
                )
                .with_span(call.span));
            }
        };
        Ok(PipelineData::Value(Value::String(out)))
    }
}

struct WhereCmd;
impl Command for WhereCmd {
    fn name(&self) -> &str {
        "where"
    }
    fn description(&self) -> &str {
        "Kayıt listesini koşula göre filtreler"
    }
    fn signature(&self) -> Signature {
        Signature {
            usage: "where <alan> <==|!=|>|>=|<|<=|contains> <değer>".to_string(),
            flags: Vec::new(),
            accepts_pipeline_input: true,
        }
    }
    fn run(&self, _ctx: &mut ExecutionContext, call: &EvaluatedCall, input: PipelineData) -> Result<PipelineData, ShellError> {
        let field = call.arg_string(0).ok_or_else(|| {
            ShellError::new("WHERE_ARGS", "Kullanım: `where <alan> <op> <değer>`").with_span(call.span)
        })?;
        let op = call.arg_string(1).ok_or_else(|| {
            ShellError::new("WHERE_ARGS", "Operatör belirtin: `==`, `!=`, `>`, `>=`, `<`, `<=`, `contains`").with_span(call.span)
        })?;
        let target = call.args.get(2).cloned().ok_or_else(|| {
            ShellError::new("WHERE_ARGS", "Karşılaştırma değeri belirtin").with_span(call.span)
        })?;

        let Value::List(items) = input.into_value() else {
            return Err(ShellError::new("WHERE_TYPE", "`where` yalnızca liste/tablo girdisi kabul eder").with_span(call.span));
        };

        let mut filtered = Vec::new();
        for item in items {
            if let Value::Record(ref map) = item {
                if let Some(val) = map.get(&field) {
                    if match_condition(val, &op, &target) {
                        filtered.push(item);
                    }
                }
            }
        }
        Ok(PipelineData::Value(Value::List(filtered)))
    }
}

struct SortByCmd;
impl Command for SortByCmd {
    fn name(&self) -> &str {
        "sort-by"
    }
    fn description(&self) -> &str {
        "Kayıt listesini belirtilen alana göre sıralar"
    }
    fn signature(&self) -> Signature {
        Signature {
            usage: "sort-by <alan> [--reverse]".to_string(),
            flags: vec!["--reverse".to_string()],
            accepts_pipeline_input: true,
        }
    }
    fn completions(&self) -> Vec<CompletionSpec> {
        vec![CompletionSpec { value: "--reverse".to_string(), description: "Azalan sıralama".to_string() }]
    }
    fn run(&self, _ctx: &mut ExecutionContext, call: &EvaluatedCall, input: PipelineData) -> Result<PipelineData, ShellError> {
        let field = call.arg_string(0).ok_or_else(|| {
            ShellError::new("SORT_ARGS", "Kullanım: `sort-by <alan> [--reverse]`").with_span(call.span)
        })?;
        let reverse = call.args.iter().any(|a| a.to_plain_string() == "--reverse" || a.to_plain_string() == "-r");

        let Value::List(mut items) = input.into_value() else {
            return Err(ShellError::new("SORT_TYPE", "`sort-by` yalnızca liste/tablo girdisi kabul eder").with_span(call.span));
        };

        items.sort_by(|a, b| {
            let va = match a {
                Value::Record(m) => m.get(&field),
                _ => None,
            };
            let vb = match b {
                Value::Record(m) => m.get(&field),
                _ => None,
            };
            let ord = compare_opt_values(va, vb);
            if reverse { ord.reverse() } else { ord }
        });

        Ok(PipelineData::Value(Value::List(items)))
    }
}

struct SelectCmd;
impl Command for SelectCmd {
    fn name(&self) -> &str {
        "select"
    }
    fn description(&self) -> &str {
        "Kayıt veya tablodan yalnızca belirtilen sütunları seçer"
    }
    fn signature(&self) -> Signature {
        Signature {
            usage: "select <sütun1> [sütun2 ...]".to_string(),
            flags: Vec::new(),
            accepts_pipeline_input: true,
        }
    }
    fn run(&self, _ctx: &mut ExecutionContext, call: &EvaluatedCall, input: PipelineData) -> Result<PipelineData, ShellError> {
        if call.args.is_empty() {
            return Err(ShellError::new("SELECT_ARGS", "En az bir sütun adı belirtin").with_span(call.span));
        }
        let cols: Vec<String> = call.args.iter().map(Value::to_plain_string).collect();
        match input.into_value() {
            Value::List(items) => {
                let projected: Vec<Value> = items
                    .into_iter()
                    .filter_map(|item| match item {
                        Value::Record(map) => {
                            let mut out = BTreeMap::new();
                            for c in &cols {
                                if let Some(v) = map.get(c) {
                                    out.insert(c.clone(), v.clone());
                                }
                            }
                            Some(Value::Record(out))
                        }
                        _ => None,
                    })
                    .collect();
                Ok(PipelineData::Value(Value::List(projected)))
            }
            Value::Record(map) => {
                let mut out = BTreeMap::new();
                for c in &cols {
                    if let Some(v) = map.get(c) {
                        out.insert(c.clone(), v.clone());
                    }
                }
                Ok(PipelineData::Value(Value::Record(out)))
            }
            other => Ok(PipelineData::Value(other)),
        }
    }
}

struct TableCmd;
impl Command for TableCmd {
    fn name(&self) -> &str {
        "table"
    }
    fn description(&self) -> &str {
        "Yapılandırılmış veriyi biçimlendirilmiş tablo olarak gösterir"
    }
    fn signature(&self) -> Signature {
        Signature {
            usage: "table".to_string(),
            flags: Vec::new(),
            accepts_pipeline_input: true,
        }
    }
    fn run(&self, _ctx: &mut ExecutionContext, _call: &EvaluatedCall, input: PipelineData) -> Result<PipelineData, ShellError> {
        let rendered = input.into_value().render_terminal();
        Ok(PipelineData::Value(Value::String(rendered)))
    }
}

fn match_condition(left: &Value, op: &str, right: &Value) -> bool {
    match op {
        "==" | "=" => values_equal(left, right),
        "!=" => !values_equal(left, right),
        "contains" => left.to_plain_string().contains(&right.to_plain_string()),
        ">" => compare_values(left, right) == std::cmp::Ordering::Greater,
        ">=" => compare_values(left, right) != std::cmp::Ordering::Less,
        "<" => compare_values(left, right) == std::cmp::Ordering::Less,
        "<=" => compare_values(left, right) != std::cmp::Ordering::Greater,
        _ => false,
    }
}

fn values_equal(a: &Value, b: &Value) -> bool {
    if a == b {
        return true;
    }
    match (as_number(a), as_number(b)) {
        (Some(x), Some(y)) => (x - y).abs() < f64::EPSILON,
        _ => a.to_plain_string() == b.to_plain_string(),
    }
}

fn as_number(v: &Value) -> Option<f64> {
    match v {
        Value::Int(n) => Some(*n as f64),
        Value::Float(f) => Some(*f),
        Value::String(s) => s.parse::<f64>().ok(),
        _ => None,
    }
}

fn compare_values(a: &Value, b: &Value) -> std::cmp::Ordering {
    if let (Some(x), Some(y)) = (as_number(a), as_number(b)) {
        return x.partial_cmp(&y).unwrap_or(std::cmp::Ordering::Equal);
    }
    a.to_plain_string().cmp(&b.to_plain_string())
}

fn compare_opt_values(a: Option<&Value>, b: Option<&Value>) -> std::cmp::Ordering {
    match (a, b) {
        (Some(x), Some(y)) => compare_values(x, y),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => std::cmp::Ordering::Equal,
    }
}

pub fn parse_json(text: &str) -> Result<Value, ShellError> {
    let raw: serde_json::Value = serde_json::from_str(text)
        .map_err(|e| ShellError::new("JSON_PARSE", format!("JSON ayrıştırılamadı: {}", e)))?;
    Ok(json_to_value(raw))
}

fn json_to_value(v: serde_json::Value) -> Value {
    match v {
        serde_json::Value::Null => Value::Nothing,
        serde_json::Value::Bool(b) => Value::Bool(b),
        serde_json::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Value::Int(i)
            } else {
                Value::Float(n.as_f64().unwrap_or(0.0))
            }
        }
        serde_json::Value::String(s) => Value::String(s),
        serde_json::Value::Array(arr) => Value::List(arr.into_iter().map(json_to_value).collect()),
        serde_json::Value::Object(obj) => {
            let mut map = BTreeMap::new();
            for (k, val) in obj {
                map.insert(k, json_to_value(val));
            }
            Value::Record(map)
        }
    }
}

fn value_to_json(v: &Value) -> serde_json::Value {
    match v {
        Value::Nothing => serde_json::Value::Null,
        Value::Bool(b) => serde_json::Value::Bool(*b),
        Value::Int(i) => serde_json::Value::Number((*i).into()),
        Value::Float(f) => serde_json::Number::from_f64(*f)
            .map(serde_json::Value::Number)
            .unwrap_or(serde_json::Value::Null),
        Value::String(s) => serde_json::Value::String(s.clone()),
        Value::List(items) => serde_json::Value::Array(items.iter().map(value_to_json).collect()),
        Value::Record(map) => {
            let mut obj = serde_json::Map::new();
            for (k, val) in map {
                obj.insert(k.clone(), value_to_json(val));
            }
            serde_json::Value::Object(obj)
        }
        Value::Binary(b) => serde_json::Value::String(format!("<binary {} bytes>", b.len())),
    }
}

pub fn to_json(value: &Value) -> Result<String, ShellError> {
    serde_json::to_string_pretty(&value_to_json(value))
        .map_err(|e| ShellError::new("JSON_ENCODE", format!("JSON oluşturulamadı: {}", e)))
}

pub fn parse_csv(text: &str) -> Result<Value, ShellError> {
    let mut rdr = csv::Reader::from_reader(text.as_bytes());
    let headers: Vec<String> = rdr
        .headers()
        .map_err(|e| ShellError::new("CSV_PARSE", format!("CSV başlıkları okunamadı: {}", e)))?
        .iter()
        .map(|s| s.to_string())
        .collect();

    let mut rows = Vec::new();
    for result in rdr.records() {
        let rec = result
            .map_err(|e| ShellError::new("CSV_PARSE", format!("CSV satırı okunamadı: {}", e)))?;
        let mut map = BTreeMap::new();
        for (i, h) in headers.iter().enumerate() {
            let cell = rec.get(i).unwrap_or("");
            let val = if let Ok(n) = cell.parse::<i64>() {
                Value::Int(n)
            } else if let Ok(f) = cell.parse::<f64>() {
                Value::Float(f)
            } else {
                Value::String(cell.to_string())
            };
            map.insert(h.clone(), val);
        }
        rows.push(Value::Record(map));
    }
    Ok(Value::List(rows))
}

pub fn to_csv(value: &Value) -> Result<String, ShellError> {
    let Value::List(items) = value else {
        return Err(ShellError::new("CSV_ENCODE", "`to csv` yalnızca kayıt listesi kabul eder"));
    };
    let mut headers: Vec<String> = Vec::new();
    for item in items {
        if let Value::Record(map) = item {
            for k in map.keys() {
                if !headers.contains(k) {
                    headers.push(k.clone());
                }
            }
        }
    }
    let mut wtr = csv::Writer::from_writer(Vec::new());
    wtr.write_record(&headers)
        .map_err(|e| ShellError::new("CSV_ENCODE", format!("CSV yazılamadı: {}", e)))?;
    for item in items {
        if let Value::Record(map) = item {
            let row: Vec<String> = headers
                .iter()
                .map(|h| map.get(h).map(Value::to_plain_string).unwrap_or_default())
                .collect();
            wtr.write_record(&row)
                .map_err(|e| ShellError::new("CSV_ENCODE", format!("CSV satırı yazılamadı: {}", e)))?;
        }
    }
    let bytes = wtr
        .into_inner()
        .map_err(|e| ShellError::new("CSV_ENCODE", format!("CSV tamamlanamadı: {}", e)))?;
    String::from_utf8(bytes)
        .map_err(|e| ShellError::new("CSV_ENCODE", format!("UTF-8 hatası: {}", e)))
}

pub fn parse_toml(text: &str) -> Result<Value, ShellError> {
    let raw: toml::Value = toml::from_str(text)
        .map_err(|e| ShellError::new("TOML_PARSE", format!("TOML ayrıştırılamadı: {}", e)))?;
    Ok(toml_to_value(raw))
}

fn toml_to_value(v: toml::Value) -> Value {
    match v {
        toml::Value::String(s) => Value::String(s),
        toml::Value::Integer(i) => Value::Int(i),
        toml::Value::Float(f) => Value::Float(f),
        toml::Value::Boolean(b) => Value::Bool(b),
        toml::Value::Datetime(d) => Value::String(d.to_string()),
        toml::Value::Array(arr) => Value::List(arr.into_iter().map(toml_to_value).collect()),
        toml::Value::Table(tbl) => {
            let mut map = BTreeMap::new();
            for (k, val) in tbl {
                map.insert(k, toml_to_value(val));
            }
            Value::Record(map)
        }
    }
}

fn value_to_toml(v: &Value) -> toml::Value {
    match v {
        Value::Nothing => toml::Value::String(String::new()),
        Value::Bool(b) => toml::Value::Boolean(*b),
        Value::Int(i) => toml::Value::Integer(*i),
        Value::Float(f) => toml::Value::Float(*f),
        Value::String(s) => toml::Value::String(s.clone()),
        Value::List(items) => toml::Value::Array(items.iter().map(value_to_toml).collect()),
        Value::Record(map) => {
            let mut tbl = toml::map::Map::new();
            for (k, val) in map {
                tbl.insert(k.clone(), value_to_toml(val));
            }
            toml::Value::Table(tbl)
        }
        Value::Binary(b) => toml::Value::String(format!("<binary {} bytes>", b.len())),
    }
}

pub fn to_toml(value: &Value) -> Result<String, ShellError> {
    toml::to_string_pretty(&value_to_toml(value))
        .map_err(|e| ShellError::new("TOML_ENCODE", format!("TOML oluşturulamadı: {}", e)))
}


struct OpenCmd;
impl Command for OpenCmd {
    fn name(&self) -> &str {
        "open"
    }
    fn description(&self) -> &str {
        "Dosyayı okur; .json/.csv/.toml uzantılarını otomatik ayrıştırır"
    }
    fn signature(&self) -> Signature {
        Signature {
            usage: "open <dosya>".to_string(),
            flags: Vec::new(),
            accepts_pipeline_input: false,
        }
    }
    fn run(&self, _ctx: &mut ExecutionContext, call: &EvaluatedCall, _input: PipelineData) -> Result<PipelineData, ShellError> {
        let path_str = call.arg_string(0).ok_or_else(|| {
            ShellError::new("OPEN_ARGS", "Kullanım: `open <dosya>`").with_span(call.span)
        })?;
        const MAX_OPEN_BYTES: u64 = 32 * 1024 * 1024;
        let meta = std::fs::metadata(&path_str).map_err(|e| {
            ShellError::new("OPEN_FAILED", format!("`{}` denetlenemedi: {}", path_str, e)).with_span(call.span)
        })?;
        if !meta.is_file() {
            return Err(ShellError::new("OPEN_NOT_FILE", format!("`{}` düzenli bir dosya değil", path_str)).with_span(call.span));
        }
        if meta.len() > MAX_OPEN_BYTES {
            return Err(ShellError::new("OPEN_TOO_LARGE", "Dosya 32 MiB sınırını aşıyor").with_span(call.span));
        }
        let text = std::fs::read_to_string(&path_str).map_err(|e| {
            ShellError::new("OPEN_FAILED", format!("`{}` okunamadı: {}", path_str, e)).with_span(call.span)
        })?;
        let ext = std::path::Path::new(&path_str)
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase());
        let val = match ext.as_deref() {
            Some("json") => parse_json(&text)?,
            Some("csv") => parse_csv(&text)?,
            Some("toml") => parse_toml(&text)?,
            _ => Value::String(text),
        };
        Ok(PipelineData::Value(val))
    }
}

struct GroupByCmd;
impl Command for GroupByCmd {
    fn name(&self) -> &str {
        "group-by"
    }
    fn description(&self) -> &str {
        "Kayıt listesini bir alana göre gruplayıp sayar"
    }
    fn signature(&self) -> Signature {
        Signature {
            usage: "group-by <alan>".to_string(),
            flags: Vec::new(),
            accepts_pipeline_input: true,
        }
    }
    fn run(&self, _ctx: &mut ExecutionContext, call: &EvaluatedCall, input: PipelineData) -> Result<PipelineData, ShellError> {
        let field = call.arg_string(0).ok_or_else(|| {
            ShellError::new("GROUP_BY_ARGS", "Kullanım: `group-by <alan>`").with_span(call.span)
        })?;
        let Value::List(rows) = input.into_value() else {
            return Err(ShellError::new("GROUP_BY_TYPE", "`group-by` liste girdisi bekler").with_span(call.span));
        };
        let mut counts: BTreeMap<String, i64> = BTreeMap::new();
        for row in rows {
            let key = match row {
                Value::Record(map) => map
                    .get(&field)
                    .map(Value::to_plain_string)
                    .unwrap_or_else(|| "<boş>".to_string()),
                other => other.to_plain_string(),
            };
            *counts.entry(key).or_insert(0) += 1;
        }
        let result: Vec<Value> = counts
            .into_iter()
            .map(|(k, c)| {
                let mut m = BTreeMap::new();
                m.insert(field.clone(), Value::String(k));
                m.insert("count".to_string(), Value::Int(c));
                Value::Record(m)
            })
            .collect();
        Ok(PipelineData::Value(Value::List(result)))
    }
}

struct UniqCmd;
impl Command for UniqCmd {
    fn name(&self) -> &str {
        "uniq"
    }
    fn description(&self) -> &str {
        "Yinelenen satır veya değerleri kaldırır (ilk sırayı korur)"
    }
    fn signature(&self) -> Signature {
        Signature {
            usage: "uniq".to_string(),
            flags: Vec::new(),
            accepts_pipeline_input: true,
        }
    }
    fn run(&self, _ctx: &mut ExecutionContext, _call: &EvaluatedCall, input: PipelineData) -> Result<PipelineData, ShellError> {
        let mut seen = std::collections::HashSet::new();
        match input.into_value() {
            Value::List(items) => {
                let mut out = Vec::new();
                for item in items {
                    let key = format!("{:?}", item);
                    if seen.insert(key) {
                        out.push(item);
                    }
                }
                Ok(PipelineData::Value(Value::List(out)))
            }
            Value::String(s) => {
                let lines: Vec<&str> = s.lines().filter(|l| seen.insert(l.to_string())).collect();
                Ok(PipelineData::Value(Value::String(lines.join("
"))))
            }
            other => Ok(PipelineData::Value(other)),
        }
    }
}

struct ReverseCmd;
impl Command for ReverseCmd {
    fn name(&self) -> &str {
        "reverse"
    }
    fn description(&self) -> &str {
        "Liste veya metin satırlarının sırasını tersine çevirir"
    }
    fn signature(&self) -> Signature {
        Signature {
            usage: "reverse".to_string(),
            flags: Vec::new(),
            accepts_pipeline_input: true,
        }
    }
    fn run(&self, _ctx: &mut ExecutionContext, _call: &EvaluatedCall, input: PipelineData) -> Result<PipelineData, ShellError> {
        match input.into_value() {
            Value::List(mut items) => {
                items.reverse();
                Ok(PipelineData::Value(Value::List(items)))
            }
            Value::String(s) => {
                let mut lines: Vec<&str> = s.lines().collect();
                lines.reverse();
                Ok(PipelineData::Value(Value::String(lines.join("
"))))
            }
            other => Ok(PipelineData::Value(other)),
        }
    }
}

struct CountCmd;
impl Command for CountCmd {
    fn name(&self) -> &str {
        "count"
    }
    fn description(&self) -> &str {
        "Liste öğe sayısını veya metin satır sayısını döndürür"
    }
    fn signature(&self) -> Signature {
        Signature {
            usage: "count".to_string(),
            flags: Vec::new(),
            accepts_pipeline_input: true,
        }
    }
    fn run(&self, _ctx: &mut ExecutionContext, _call: &EvaluatedCall, input: PipelineData) -> Result<PipelineData, ShellError> {
        let n = match input.into_value() {
            Value::List(items) => items.len() as i64,
            Value::Record(map) => map.len() as i64,
            Value::String(s) => s.lines().count() as i64,
            Value::Nothing => 0,
            _ => 1,
        };
        Ok(PipelineData::Value(Value::Int(n)))
    }
}


struct SaveCmd;
impl Command for SaveCmd {
    fn name(&self) -> &str {
        "save"
    }
    fn description(&self) -> &str {
        "Pipeline verisini dosyaya kaydeder (.json, .csv, .toml otomatik dönüştürülür)"
    }
    fn signature(&self) -> Signature {
        Signature {
            usage: "save <dosya>".to_string(),
            flags: Vec::new(),
            accepts_pipeline_input: true,
        }
    }
    fn run(&self, _ctx: &mut ExecutionContext, call: &EvaluatedCall, input: PipelineData) -> Result<PipelineData, ShellError> {
        let path_str = call.arg_string(0).ok_or_else(|| {
            ShellError::new("SAVE_ARGS", "Kullanım: `save <dosya>`").with_span(call.span)
        })?;
        let val = input.into_value();
        let ext = std::path::Path::new(&path_str)
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase());
        let text = match ext.as_deref() {
            Some("json") => to_json(&val)?,
            Some("csv") => to_csv(&val)?,
            Some("toml") => to_toml(&val)?,
            _ => val.to_plain_string(),
        };
        let p = std::path::Path::new(&path_str);
        if let Some(parent) = p.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(|e| {
                    ShellError::new("SAVE_DIR", format!("Üst dizin oluşturulamadı: {}", e)).with_span(call.span)
                })?;
            }
        }
        std::fs::write(p, &text).map_err(|e| {
            ShellError::new("SAVE_FAILED", format!("`{}` yazılamadı: {}", path_str, e)).with_span(call.span)
        })?;
        Ok(PipelineData::Value(Value::String(format!("Kaydedildi: {} ({} bayt)", path_str, text.len()))))
    }
}

struct SkipCmd;
impl Command for SkipCmd {
    fn name(&self) -> &str {
        "skip"
    }
    fn description(&self) -> &str {
        "Listedeki veya metindeki ilk N öğeyi/satırı atlar"
    }
    fn signature(&self) -> Signature {
        Signature {
            usage: "skip <adet>".to_string(),
            flags: Vec::new(),
            accepts_pipeline_input: true,
        }
    }
    fn run(&self, _ctx: &mut ExecutionContext, call: &EvaluatedCall, input: PipelineData) -> Result<PipelineData, ShellError> {
        let n = call.arg_int(0).unwrap_or(1).max(0) as usize;
        match input.into_value() {
            Value::List(items) => Ok(PipelineData::Value(Value::List(items.into_iter().skip(n).collect()))),
            Value::String(s) => Ok(PipelineData::Value(Value::String(s.lines().skip(n).collect::<Vec<_>>().join("\n")))),
            other => Ok(PipelineData::Value(other)),
        }
    }
}

struct TakeCmd;
impl Command for TakeCmd {
    fn name(&self) -> &str {
        "take"
    }
    fn description(&self) -> &str {
        "Listedeki veya metindeki ilk N öğeyi/satırı alır"
    }
    fn signature(&self) -> Signature {
        Signature {
            usage: "take <adet>".to_string(),
            flags: Vec::new(),
            accepts_pipeline_input: true,
        }
    }
    fn run(&self, _ctx: &mut ExecutionContext, call: &EvaluatedCall, input: PipelineData) -> Result<PipelineData, ShellError> {
        let n = call.arg_int(0).unwrap_or(1).max(0) as usize;
        match input.into_value() {
            Value::List(items) => Ok(PipelineData::Value(Value::List(items.into_iter().take(n).collect()))),
            Value::String(s) => Ok(PipelineData::Value(Value::String(s.lines().take(n).collect::<Vec<_>>().join("\n")))),
            other => Ok(PipelineData::Value(other)),
        }
    }
}

struct GetCmd;
impl Command for GetCmd {
    fn name(&self) -> &str {
        "get"
    }
    fn description(&self) -> &str {
        "Kayıt, liste veya tablo içinden belirtilen alanı/indeksi çıkarır"
    }
    fn signature(&self) -> Signature {
        Signature {
            usage: "get <alan_veya_indeks>".to_string(),
            flags: Vec::new(),
            accepts_pipeline_input: true,
        }
    }
    fn run(&self, _ctx: &mut ExecutionContext, call: &EvaluatedCall, input: PipelineData) -> Result<PipelineData, ShellError> {
        let key = call.arg_string(0).ok_or_else(|| {
            ShellError::new("GET_ARGS", "Kullanım: `get <alan_veya_indeks>`").with_span(call.span)
        })?;
        let val = input.into_value();
        match val {
            Value::Record(map) => Ok(PipelineData::Value(map.get(&key).cloned().unwrap_or(Value::Nothing))),
            Value::List(items) => {
                if let Ok(idx) = key.parse::<usize>() {
                    Ok(PipelineData::Value(items.get(idx).cloned().unwrap_or(Value::Nothing)))
                } else {
                    let col: Vec<Value> = items
                        .into_iter()
                        .filter_map(|it| match it {
                            Value::Record(m) => m.get(&key).cloned(),
                            _ => None,
                        })
                        .collect();
                    Ok(PipelineData::Value(Value::List(col)))
                }
            }
            _ => Ok(PipelineData::Value(Value::Nothing)),
        }
    }
}

struct FlattenCmd;
impl Command for FlattenCmd {
    fn name(&self) -> &str {
        "flatten"
    }
    fn description(&self) -> &str {
        "İç içe geçmiş listeleri tek seviyeye düzleştirir"
    }
    fn signature(&self) -> Signature {
        Signature {
            usage: "flatten".to_string(),
            flags: Vec::new(),
            accepts_pipeline_input: true,
        }
    }
    fn run(&self, _ctx: &mut ExecutionContext, _call: &EvaluatedCall, input: PipelineData) -> Result<PipelineData, ShellError> {
        match input.into_value() {
            Value::List(items) => {
                let mut out = Vec::new();
                for item in items {
                    match item {
                        Value::List(inner) => out.extend(inner),
                        other => out.push(other),
                    }
                }
                Ok(PipelineData::Value(Value::List(out)))
            }
            other => Ok(PipelineData::Value(other)),
        }
    }
}

struct JoinCmd;
impl Command for JoinCmd {
    fn name(&self) -> &str {
        "join"
    }
    fn description(&self) -> &str {
        "Liste öğelerini belirtilen ayraçla birleştirir"
    }
    fn signature(&self) -> Signature {
        Signature {
            usage: "join [ayraç]".to_string(),
            flags: Vec::new(),
            accepts_pipeline_input: true,
        }
    }
    fn run(&self, _ctx: &mut ExecutionContext, call: &EvaluatedCall, input: PipelineData) -> Result<PipelineData, ShellError> {
        let sep = call.arg_string(0).unwrap_or_else(|| ", ".to_string());
        match input.into_value() {
            Value::List(items) => {
                let parts: Vec<String> = items.iter().map(Value::to_plain_string).collect();
                Ok(PipelineData::Value(Value::String(parts.join(&sep))))
            }
            other => Ok(PipelineData::Value(other)),
        }
    }
}


struct SortCmd;
impl Command for SortCmd {
    fn name(&self) -> &str {
        "sort"
    }
    fn description(&self) -> &str {
        "Metin satırlarını veya listeyi sıralar (-r ile tersine)"
    }
    fn signature(&self) -> Signature {
        Signature {
            usage: "sort [-r]".to_string(),
            flags: vec!["-r".to_string()],
            accepts_pipeline_input: true,
        }
    }
    fn run(&self, _ctx: &mut ExecutionContext, call: &EvaluatedCall, input: PipelineData) -> Result<PipelineData, ShellError> {
        let rev = call.arg_string(0).as_deref() == Some("-r");
        match input.into_value() {
            Value::List(mut items) => {
                items.sort_by_key(Value::to_plain_string);
                if rev {
                    items.reverse();
                }
                Ok(PipelineData::Value(Value::List(items)))
            }
            Value::String(s) => {
                let mut lines: Vec<&str> = s.lines().collect();
                lines.sort_unstable();
                if rev {
                    lines.reverse();
                }
                Ok(PipelineData::Value(Value::String(lines.join("\n"))))
            }
            other => Ok(PipelineData::Value(other)),
        }
    }
}


struct MathCmd;
impl Command for MathCmd {
    fn name(&self) -> &str {
        "math"
    }
    fn description(&self) -> &str {
        "Sayısal liste, tablo sütunu veya satırlar üzerinde istatistik hesaplar (sum, avg, min, max, median)"
    }
    fn signature(&self) -> Signature {
        Signature {
            usage: "math <sum|avg|min|max|median> [alan]".to_string(),
            flags: Vec::new(),
            accepts_pipeline_input: true,
        }
    }
    fn completions(&self) -> Vec<CompletionSpec> {
        vec![
            CompletionSpec { value: "sum".to_string(), description: "Toplam".to_string() },
            CompletionSpec { value: "avg".to_string(), description: "Ortalama".to_string() },
            CompletionSpec { value: "min".to_string(), description: "En küçük değer".to_string() },
            CompletionSpec { value: "max".to_string(), description: "En büyük değer".to_string() },
            CompletionSpec { value: "median".to_string(), description: "Medyan".to_string() },
        ]
    }
    fn run(&self, _ctx: &mut ExecutionContext, call: &EvaluatedCall, input: PipelineData) -> Result<PipelineData, ShellError> {
        let op = call.arg_string(0).ok_or_else(|| {
            ShellError::new("MATH_ARGS", "Kullanım: `math <sum|avg|min|max|median> [alan]`")
                .with_span(call.span)
        })?;
        let field = call.arg_string(1);
        let nums = extract_numbers(&input.into_value(), field.as_deref());
        if nums.is_empty() {
            return Err(ShellError::new("MATH_EMPTY", "Hesaplanacak sayısal değer bulunamadı")
                .with_span(call.span));
        }
        let result = match op.as_str() {
            "sum" => nums.iter().copied().sum::<f64>(),
            "avg" => nums.iter().copied().sum::<f64>() / nums.len() as f64,
            "min" => nums.iter().copied().fold(f64::INFINITY, f64::min),
            "max" => nums.iter().copied().fold(f64::NEG_INFINITY, f64::max),
            "median" => {
                let mut sorted = nums;
                sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                let mid = sorted.len() / 2;
                if sorted.len() % 2 == 1 {
                    sorted[mid]
                } else {
                    (sorted[mid - 1] + sorted[mid]) / 2.0
                }
            }
            other => {
                return Err(ShellError::new(
                    "MATH_OP",
                    format!("Desteklenmeyen işlem: `{}` (sum, avg, min, max, median)", other),
                )
                .with_span(call.span));
            }
        };
        let val = if result.fract().abs() < 1e-12 && result.abs() < i64::MAX as f64 {
            Value::Int(result.round() as i64)
        } else {
            Value::Float(result)
        };
        Ok(PipelineData::Value(val))
    }
}

fn extract_numbers(val: &Value, field: Option<&str>) -> Vec<f64> {
    let mut out = Vec::new();
    match val {
        Value::List(items) => {
            for item in items {
                match (item, field) {
                    (Value::Record(map), Some(f)) => {
                        if let Some(n) = map.get(f).and_then(as_number) {
                            out.push(n);
                        }
                    }
                    (v, None) => {
                        if let Some(n) = as_number(v) {
                            out.push(n);
                        }
                    }
                    _ => {}
                }
            }
        }
        Value::String(s) => {
            for line in s.lines() {
                if let Ok(n) = line.trim().parse::<f64>() {
                    out.push(n);
                }
            }
        }
        other => {
            if let Some(n) = as_number(other) {
                out.push(n);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use shell_core::execute;

    #[test]
    fn json_where_sort_select_pipeline() {
        let mut ctx = ExecutionContext::new();
        register(&mut ctx);
        let cmd = r#"echo '[{"name":"Zeynep","age":25},{"name":"Ali","age":16},{"name":"Mert","age":22}]' | from json | where age > 18 | sort-by name | select name"#;
        let out = execute(&mut ctx, cmd).unwrap().into_value();
        let Value::List(rows) = out else { panic!("expected list") };
        assert_eq!(rows.len(), 2);
        match &rows[0] {
            Value::Record(m) => assert_eq!(m.get("name"), Some(&Value::String("Mert".to_string()))),
            _ => panic!("expected record"),
        }
    }

    #[test]
    fn csv_round_trip() {
        let csv_in = "name,age\nAli,20\nAyse,30\n";
        let val = parse_csv(csv_in).unwrap();
        let csv_out = to_csv(&val).unwrap();
        assert!(csv_out.contains("age,name"));
        assert!(csv_out.contains("20,Ali"));
        assert!(csv_out.contains("30,Ayse"));
    }

    #[test]
    fn toml_parse_works() {
        let val = parse_toml("name = \"nextsh\"\nport = 8080\n").unwrap();
        let Value::Record(map) = val else { panic!("expected record") };
        assert_eq!(map.get("name"), Some(&Value::String("nextsh".to_string())));
        assert_eq!(map.get("port"), Some(&Value::Int(8080)));
    }

    #[test]
    fn math_pipeline_operations_work() {
        let mut ctx = ExecutionContext::new();
        register(&mut ctx);
        let cmd = r#"echo '[{"v":10},{"v":20},{"v":30}]' | from json | math avg v"#;
        let out = execute(&mut ctx, cmd).unwrap().into_value();
        assert_eq!(out, Value::Int(20));

        let cmd_sum = r#"echo '[{"v":10},{"v":20},{"v":30}]' | from json | math sum v"#;
        assert_eq!(execute(&mut ctx, cmd_sum).unwrap().into_value(), Value::Int(60));

        let cmd_med = r#"echo '[{"v":5},{"v":15},{"v":25},{"v":35}]' | from json | math median v"#;
        assert_eq!(execute(&mut ctx, cmd_med).unwrap().into_value(), Value::Int(20));
    }
}
