use super::*;
use excel::{Excel, Table};
use serde_json::{Value, json};
use std::{
    fs::File,
    io::Write,
    time::{SystemTime, UNIX_EPOCH},
};
const ASK: &str = "Thiếu thông tin. Bạn muốn thao tác trên mục nào và với dữ liệu nào?";
pub struct Observation {
    pub state: Value,
    pub options: Vec<Value>,
    pub image: Option<Vec<u8>>,
    pub question: String,
}
pub trait Host {
    fn observe(&mut self) -> Result<Observation>;
    fn execute(&mut self, a: &Value) -> Result<Value>;
    fn finish(&self) -> Result<String>;
}
struct Log {
    file: File,
    start: Instant,
}
impl Log {
    fn new() -> Result<Self> {
        let dir =
            std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("Thiếu LOCALAPPDATA")?)
                .join("Moxni/logs");
        std::fs::create_dir_all(&dir).map_err(|_| "Không tạo được thư mục log.")?;
        let ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();
        let path = dir.join(format!("agent-{ms}-{}.jsonl", std::process::id()));
        #[cfg(test)]
        println!("Log {}", path.display());
        Ok(Self {
            file: File::create_new(path).map_err(|_| "Không tạo được log.")?,
            start: Instant::now(),
        })
    }
    fn event(&mut self, n: u32, phase: &str, data: Value) -> Result<()> {
        writeln!(
            self.file,
            "{}",
            json!({"step":n,"ms":self.start.elapsed().as_millis(),"phase":phase,"data":data})
        )
        .map_err(|_| "Không ghi được log.")
    }
}
// A finite GBNF language per observation. Neither a stale id nor arbitrary
// invented content can be emitted. Check membership again after decoding.
fn grammar(options: &[Value]) -> String {
    let rules = options
        .iter()
        .map(|v| Value::String(v.to_string()).to_string())
        .collect::<Vec<_>>();
    format!("root ::= {}", rules.join(" | "))
}
pub fn run(
    goal: &str,
    generation: usize,
    host: &mut impl Host,
    check: impl Fn() -> Result<()>,
) -> Result<String> {
    let mut log = Log::new()?;
    let mut history = vec![];
    let mut n = 0;
    let result = (|| {
        for step in 1..=16 {
            n = step;
            check()?;
            if log.start.elapsed() > Duration::from_secs(180) {
                return Err(STOP);
            }
            let mut obs = host.observe()?;
            if obs.state["goal_verified"] != true {
                obs.options.push(json!({"action":"ask_user"}));
            }
            log.event(n,"observe",json!({"options":obs.options.len(),"excel":obs.state.get("excel"),"controls":obs.state["controls"].as_array().map(Vec::len)}))?;
            let context = json!({"goal":goal,"observation":obs.state,"history":history,"allowed":obs.options});
            let raw = engine::decide(generation, &context, grammar(&obs.options), obs.image)?;
            check()?;
            let action: Value = serde_json::from_str(&raw).map_err(|_| "JSON không hợp lệ.")?;
            if !obs.options.contains(&action) {
                return Err("Hành động nằm ngoài quan sát.");
            }
            let mut safe = action.clone();
            if safe["action"] == "type" {
                safe["text"] = json!("[ẩn]")
            }
            if safe["action"] == "excel_write"
                && let Some(rows) = safe["values"].as_array_mut()
            {
                rows.truncate(1);
            }
            log.event(n, "model", safe.clone())?;
            if action["action"] == "ask_user" {
                return Ok(if obs.question.is_empty() {
                    ASK.into()
                } else {
                    obs.question
                });
            }
            if action["action"] == "done" {
                return host.finish();
            }
            check()?;
            log.event(n, "execute", safe)?;
            let verified = host.execute(&action)?;
            check()?;
            let mut audit = verified.clone();
            if let Some(rows) = audit.get_mut("Value2").and_then(Value::as_array_mut) {
                rows.truncate(1);
            }
            log.event(n, "verify", audit)?;
            history.push(json!({"step":action,"result":verified}));
            if history.len() > 6 {
                history.remove(0);
            }
        }
        Err("Đã đạt giới hạn 16 bước.")
    })();
    log.event(
        n,
        if result.is_ok() { "stop" } else { "error" },
        json!(result.as_ref().map(String::as_str).unwrap_or_else(|e| *e)),
    )?;
    result
}
pub struct Spreadsheet<F> {
    table: Option<Table>,
    pub book: Option<Excel>,
    written: bool,
    check: F,
    question: Option<&'static str>,
}
fn parse(goal: &str) -> Result<Option<Table>> {
    let lower = goal.to_lowercase();
    if !lower.contains("bảng")
        && !lower.contains("table")
        && !lower.contains("ghi")
        && !lower.contains("cột")
    {
        if matches!(
            moxni_core::normalize(goal).as_str(),
            "excel" | "mo excel" | "open excel" | "mo microsoft excel"
        ) {
            return Ok(None);
        }
        return Err("Cần tạo bảng Excel nào? Hãy cho tên và các cột.");
    }
    let (head, tail) = goal
        .split_once(" gồm ")
        .or_else(|| goal.split_once(" gồm:"))
        .ok_or("Bạn muốn các cột nào? Ví dụ: gồm STT, MSSV, Họ tên.")?;
    let (_, name) = head
        .rsplit_once("bảng ")
        .or_else(|| head.rsplit_once("table "))
        .ok_or("Bạn muốn đặt tên bảng là gì?")?;
    let name = name
        .strip_prefix("lớp ")
        .unwrap_or(name)
        .trim()
        .trim_matches('"');
    if name.eq_ignore_ascii_case("lớp") {
        return Err("Bạn muốn tạo bảng cho lớp nào?");
    }
    let tail = tail
        .trim()
        .trim_end_matches('.')
        .trim_start_matches("các cột ")
        .trim_start_matches("các cột: ");
    if [" rồi ", " sau đó ", " và lưu "]
        .iter()
        .any(|s| tail.contains(s))
    {
        return Err("Hãy tách yêu cầu tiếp theo khỏi danh sách cột.");
    }
    let values = tail
        .split(';')
        .map(|row| {
            row.split(',')
                .map(|s| s.trim().trim_matches('"').to_owned())
                .collect()
        })
        .collect();
    Table::new(name.into(), values).map(Some)
}
impl<F: Fn() -> Result<()>> Spreadsheet<F> {
    pub fn new(goal: &str, check: F) -> Self {
        let (table, question) = match parse(goal) {
            Ok(t) => (t, None),
            Err(e) => (None, Some(e)),
        };
        Self {
            table,
            book: None,
            written: false,
            check,
            question,
        }
    }
}
impl<F: Fn() -> Result<()>> Host for Spreadsheet<F> {
    fn observe(&mut self) -> Result<Observation> {
        let mut options = vec![];
        let mut state = json!({"excel":"not opened"});
        if self.question.is_none() {
            if let Some(book) = &self.book {
                state = json!({"excel":book.observe()?,"table_verified":self.written});
                if let Some(table) = &self.table
                    && !self.written
                {
                    options.push(json!({"action":"excel_write","range":table.range,"values":table.values,"sheet":table.name}));
                } else {
                    options.push(json!({"action":"done"}))
                }
            } else {
                options.push(json!({"action":"open_app","name":"Excel"}))
            }
        }
        Ok(Observation {
            state,
            options,
            image: None,
            question: self
                .question
                .unwrap_or("Hãy xác nhận tên trang tính và các cột cần tạo.")
                .into(),
        })
    }
    fn execute(&mut self, a: &Value) -> Result<Value> {
        match a["action"].as_str() {
            Some("open_app") => {
                self.book = Some(Excel::open()?);
                Ok(json!({"opened":self.book.as_ref().ok_or(STOP)?.observe()?}))
            }
            Some("excel_write") => {
                let book = self.book.as_ref().ok_or(STOP)?;
                let t = self.table.as_ref().ok_or(ASK)?;
                if book.occupied(t)? {
                    confirm("Vùng ghi Excel đã có dữ liệu. Bạn có muốn ghi đè?")?;
                }
                let read = book.write(t, &self.check)?;
                self.written = true;
                Ok(
                    json!({"ListObject":t.identifier(),"range":t.range,"Value2":read,"verified":true}),
                )
            }
            _ => Err(STOP),
        }
    }
    fn finish(&self) -> Result<String> {
        let book = self.book.as_ref().ok_or(STOP)?;
        if let Some(t) = &self.table {
            let read = book.verify(t)?;
            Ok(format!(
                "Đã đọc lại Table {} • {} • {}\n{}",
                t.identifier(),
                book.observe()?,
                t.range,
                read[0].join(" | ")
            ))
        } else {
            Ok(format!("Đã mở {}", book.observe()?))
        }
    }
}
#[test]
fn missing_and_unsafe() {
    for s in [
        "mở Excel tạo bảng lớp X",
        "mở Excel, tạo bảng lớp gồm STT, MSSV",
        "tạo bảng X gồm Tên,Tên",
        "tạo bảng X gồm STT,=2+2",
        "tạo bảng X gồm A,B;1",
    ] {
        assert!(parse(s).is_err())
    }
}
#[test]
#[ignore = "creates an Excel workbook using the local model and reads it back"]
fn excel_roundtrip() {
    let path = std::env::var("MOXNI_EXCEL_TEST_PATH").unwrap();
    assert!(!std::path::Path::new(&path).exists());
    unsafe { assert!(CoInitializeEx(null(), COINIT_APARTMENTTHREADED as _) >= 0) }
    let goal = "mở Excel, tạo bảng lớp 23CNTT2 gồm STT, MSSV, Họ tên";
    let mut host = Spreadsheet::new(goal, || Ok(()));
    let result = run(goal, ai::generation(), &mut host, || Ok(()));
    engine::stop();
    println!("{result:?}");
    assert!(host.written);
    let book = host.book.as_ref().unwrap();
    book.save(&path).unwrap();
    let read = book.verify(host.table.as_ref().unwrap()).unwrap();
    assert_eq!(read[0], ["STT", "MSSV", "Họ tên"]);
    assert!(result.unwrap().contains("23CNTT2"));
    drop(host);
    unsafe { CoUninitialize() }
}
