//! Late-bound Excel COM on one STA. Never bind to a user's ActiveWorkbook.
use super::Result;
use windows::{
    Win32::System::{
        Com::*,
        Ole::{SafeArrayCreate, SafeArrayGetElement, SafeArrayPutElement},
        Variant::*,
    },
    core::{BSTR, GUID, PCWSTR, w},
};
type V = VARIANT;
const COM: &str = "Excel từ chối thao tác COM. Kiểm tra hộp thoại Excel.";
const WRONG: &str = "Không xác minh được Table và dữ liệu trong Excel.";
struct Obj(IDispatch);
impl Obj {
    fn call(&self, key: &str, flags: DISPATCH_FLAGS, mut args: Vec<V>) -> Result<V> {
        let mut id = 0;
        let mut named = -3;
        let mut out = V::default();
        let name = crate::wide(key);
        args.reverse();
        let mut p = DISPPARAMS {
            rgvarg: args.as_mut_ptr(),
            cArgs: args.len() as _,
            ..Default::default()
        };
        if flags == DISPATCH_PROPERTYPUT {
            p.rgdispidNamedArgs = &mut named;
            p.cNamedArgs = 1;
        }
        unsafe {
            self.0
                .GetIDsOfNames(&GUID::zeroed(), &PCWSTR(name.as_ptr()), 1, 1033, &mut id)
                .map_err(|_| COM)?;
            self.0
                .Invoke(
                    id,
                    &GUID::zeroed(),
                    1033,
                    flags,
                    &p,
                    Some(&mut out),
                    None,
                    None,
                )
                .map_err(|_e| {
                    #[cfg(test)]
                    eprintln!("Excel {key}: {_e}");
                    COM
                })?;
        }
        Ok(out)
    }
    fn child(&self, key: &str, args: Vec<V>) -> Result<Self> {
        let v = self.call(key, DISPATCH_PROPERTYGET | DISPATCH_METHOD, args)?;
        IDispatch::try_from(&v).map(Self).map_err(|_| COM)
    }
    fn get(&self, key: &str) -> Result<V> {
        self.call(key, DISPATCH_PROPERTYGET, vec![])
    }
    fn text(&self, key: &str) -> Result<String> {
        BSTR::try_from(&self.get(key)?)
            .map(|s| s.to_string())
            .map_err(|_| COM)
    }
    fn put(&self, key: &str, val: V) -> Result<()> {
        self.call(key, DISPATCH_PROPERTYPUT, vec![val]).map(drop)
    }
}
fn missing() -> V {
    let mut value = V::default();
    unsafe {
        let v = &mut *value.Anonymous.Anonymous;
        v.vt = VT_ERROR;
        v.Anonymous.scode = 0x80020004u32 as i32;
    }
    value
}
fn matrix(values: &[Vec<String>]) -> Result<V> {
    let mut v = V::default();
    let bounds = [values.len(), values[0].len()].map(|n| SAFEARRAYBOUND {
        cElements: n as u32,
        lLbound: 1,
    });
    unsafe {
        let array = SafeArrayCreate(VT_VARIANT, 2, bounds.as_ptr());
        if array.is_null() {
            return Err(COM);
        }
        let inner = &mut *v.Anonymous.Anonymous;
        inner.vt = VT_ARRAY | VT_VARIANT;
        inner.Anonymous.parray = array;
        for (r, row) in values.iter().enumerate() {
            for (c, text) in row.iter().enumerate() {
                let val = V::from(text.as_str());
                SafeArrayPutElement(
                    array,
                    [r as i32 + 1, c as i32 + 1].as_ptr(),
                    (&val as *const V).cast(),
                )
                .map_err(|_| COM)?;
            }
        }
    }
    Ok(v)
}
fn read(range: &Obj, rows: usize, cols: usize) -> Result<Vec<Vec<String>>> {
    let value = range.get("Value2")?;
    if rows * cols == 1 {
        return Ok(vec![vec![
            BSTR::try_from(&value).map_err(|_| WRONG)?.to_string(),
        ]]);
    }
    if value.vt() != (VT_ARRAY | VT_VARIANT) {
        return Err(WRONG);
    }
    let mut result = vec![];
    for r in 1..=rows {
        let mut row = vec![];
        for c in 1..=cols {
            let mut val = V::default();
            unsafe {
                let a = value.Anonymous.Anonymous.Anonymous.parray;
                SafeArrayGetElement(
                    a,
                    [r as i32, c as i32].as_ptr(),
                    (&mut val as *mut V).cast(),
                )
                .map_err(|_| WRONG)?;
            }
            row.push(BSTR::try_from(&val).map_err(|_| WRONG)?.to_string())
        }
        result.push(row)
    }
    Ok(result)
}
#[derive(Debug, Clone)]
pub struct Table {
    pub name: String,
    pub range: String,
    pub values: Vec<Vec<String>>,
}
impl Table {
    pub fn new(name: String, values: Vec<Vec<String>>) -> Result<Self> {
        let cols = values.first().map_or(0, Vec::len);
        if !(1..=26).contains(&cols)
            || values.len() > 1000
            || name.is_empty()
            || name.encode_utf16().count() > 31
            || name.contains(['[', ']', '*', '?', ':', '/', '\\', '\''])
            || values.iter().any(|row| {
                row.len() != cols
                    || row.iter().any(|v| {
                        v.trim().is_empty()
                            || v.trim_start().starts_with(['=', '+', '-', '@'])
                            || v.chars().any(char::is_control)
                    })
            })
            || values[0].iter().enumerate().any(|(i, s)| {
                values[0][..i]
                    .iter()
                    .any(|a| a.to_lowercase() == s.to_lowercase())
            })
        {
            return Err(
                "Hãy cung cấp tên trang tính và 1–26 tiêu đề khác nhau, không chứa công thức.",
            );
        }
        let range = format!("A1:{}{}", (b'A' + cols as u8 - 1) as char, values.len());
        Ok(Self {
            name,
            range,
            values,
        })
    }
    fn address(&self, rows: usize) -> String {
        format!(
            "A1:{}{}",
            (b'A' + self.values[0].len() as u8 - 1) as char,
            rows
        )
    }
    pub fn identifier(&self) -> String {
        format!(
            "Moxni_{}",
            self.name
                .chars()
                .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '_' })
                .collect::<String>()
        )
    }
}
pub struct Excel {
    sheet: Obj,
    book: Obj,
    app: Obj,
}
impl Excel {
    pub fn open() -> Result<Self> {
        let app = unsafe {
            let cls =
                CLSIDFromProgID(w!("Excel.Application")).map_err(|_| "Máy chưa có Excel COM.")?;
            Obj(CoCreateInstance(&cls, None, CLSCTX_LOCAL_SERVER).map_err(|_| COM)?)
        };
        app.put("Visible", true.into())?;
        let book = app
            .child("Workbooks", vec![])?
            .child("Add", vec![(-4167i32).into()])?;
        let sheet = book
            .child("Worksheets", vec![])?
            .child("Item", vec![1.into()])?;
        let excel = Self { sheet, book, app };
        excel.observe()?;
        Ok(excel)
    }
    pub fn observe(&self) -> Result<String> {
        if !bool::try_from(&self.app.get("Visible")?).map_err(|_| COM)? {
            return Err(COM);
        }
        Ok(format!(
            "{} / {}",
            self.book.text("Name")?,
            self.sheet.text("Name")?
        ))
    }
    fn range(&self, address: &str) -> Result<Obj> {
        self.sheet.child("Range", vec![address.into()])
    }
    pub fn occupied(&self, t: &Table) -> Result<bool> {
        let range = self.range(&t.address(t.values.len().max(2)))?;
        let count = self.app.child("WorksheetFunction", vec![])?.call(
            "CountA",
            DISPATCH_METHOD,
            vec![range.0.into()],
        )?;
        Ok(f64::try_from(&count).map_err(|_| COM)? > 0.)
    }
    pub fn write(&self, t: &Table, check: impl Fn() -> Result<()>) -> Result<Vec<Vec<String>>> {
        check()?;
        let range = self.range(&t.range)?;
        let table_area = self.range(&t.address(t.values.len().max(2)))?;
        self.sheet.put("Name", t.name.as_str().into())?;
        check()?;
        range.put("NumberFormat", "@".into())?;
        range.put("Value2", matrix(&t.values)?)?;
        check()?;
        let list = self.sheet.child("ListObjects", vec![])?.child(
            "Add",
            vec![1.into(), table_area.0.into(), missing(), 1.into()],
        )?;
        list.put("Name", t.identifier().as_str().into())?;
        list.put("TableStyle", "TableStyleMedium2".into())?;
        range
            .child("Columns", vec![])?
            .call("AutoFit", DISPATCH_METHOD, vec![])?;
        self.verify(t)
    }
    pub fn verify(&self, t: &Table) -> Result<Vec<Vec<String>>> {
        let sheet = self
            .book
            .child("Worksheets", vec![])?
            .child("Item", vec![t.name.as_str().into()])?;
        let object = sheet
            .child("ListObjects", vec![])?
            .child("Item", vec![t.identifier().as_str().into()])?;
        let headers = object.child("HeaderRowRange", vec![])?;
        let cols = t.values[0].len();
        let actual = read(&self.range(&t.range)?, t.values.len(), cols)?;
        if actual != t.values
            || read(&headers, 1, cols)?[0] != t.values[0]
            || cols > 1 && headers.text("Address")?.replace('$', "") != t.address(1)
        {
            return Err(WRONG);
        }
        Ok(actual)
    }
    #[cfg(test)]
    pub fn save(&self, path: &str) -> Result<()> {
        self.book
            .call("SaveAs", DISPATCH_METHOD, vec![path.into(), 51.into()])
            .map(drop)
    }
}
