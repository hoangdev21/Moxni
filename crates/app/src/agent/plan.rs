use super::*;
use serde_json::{Value, json};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Field,
    Toggle,
    Choice,
    Button,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Control {
    pub label: String,
    pub kind: Kind,
}
#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    Fill(String),
    Set(bool),
    Select,
    Press(String),
    Click(Vec<String>),
}
#[derive(Debug, PartialEq, Eq)]
pub struct Step {
    pub index: usize,
    pub action: Action,
}

const BAD: &str =
    "Không có kế hoạch hợp lệ. Thử: nhập \"Xin chào\" vào \"Tên\" rồi bật \"Ghi nhớ\".";
const MISSING: &str =
    "Không tìm thấy duy nhất một phần tử phù hợp. Kiểm tra nhãn hoặc gõ agent list.";

fn safe(s: &str) -> bool {
    !s.trim().is_empty()
        && s.encode_utf16().count() <= 256
        && !s
            .chars()
            .any(|c| c.is_control() || matches!(c,'\u{2028}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
}

fn find(items: &[Control], kind: Kind, name: &str) -> Result<usize> {
    let mut ids = items.iter().enumerate().filter(|(_, v)| {
        v.kind == kind && (name.is_empty() || v.label.to_lowercase() == name.to_lowercase())
    });
    let (i, _) = ids.next().ok_or(MISSING)?;
    if ids.next().is_some() {
        return Err(MISSING);
    }
    Ok(i)
}

// Quoted data is kept verbatim, never split at a word inside the quote.
fn direct(goal: &str, items: &[Control]) -> Result<Option<Vec<Step>>> {
    let pieces: Vec<_> = goal.split('"').collect();
    if pieces.len().is_multiple_of(2) {
        return Err(BAD);
    }
    let mut result = Vec::new();
    let mut i = 0;
    while i < pieces.len() {
        let verb = pieces[i].trim().to_lowercase();
        let verb = if i == 0 {
            &verb[..]
        } else {
            if verb.is_empty() && i + 1 == pieces.len() {
                break;
            }
            verb.strip_prefix("rồi ")
                .or_else(|| verb.strip_prefix("roi "))
                .ok_or(BAD)?
        };
        let arg = || pieces.get(i + 1).copied().filter(|x| safe(x)).ok_or(BAD);
        let link = pieces
            .get(i + 2)
            .map(|v| v.trim().to_lowercase())
            .unwrap_or_default();
        let (kind, name, action) = match verb {
            "nhập" | "nhap" | "type" => {
                let data = arg()?.to_owned();
                let name = if matches!(link.as_str(), "vào" | "vao" | "into") {
                    i += 2;
                    pieces.get(i + 1).copied().filter(|x| safe(x)).ok_or(BAD)?
                } else {
                    ""
                };
                (Kind::Field, name, Action::Fill(data))
            }
            "bật" | "bat" | "tắt" | "tat" => (
                Kind::Toggle,
                arg()?,
                Action::Set(matches!(verb, "bật" | "bat")),
            ),
            "chọn" | "chon" => (Kind::Choice, arg()?, Action::Select),
            "nhấn" | "nhan" | "bấm" | "click" if matches!(link.as_str(), "chờ" | "cho") => {
                let label = arg()?;
                let expected = pieces.get(i + 3).copied().filter(|x| safe(x)).ok_or(BAD)?;
                i += 2;
                (Kind::Button, label, Action::Press(expected.to_string()))
            }
            "nhấn" | "bấm" | "click" if i > 0 => (Kind::Button, arg()?, Action::Click(vec![])),
            _ if i == 0 => return Ok(None),
            _ => return Err(BAD),
        };
        result.push(Step {
            index: find(items, kind, name)?,
            action,
        });
        i += 2;
    }
    Ok(Some(result))
}

fn validate(steps: Vec<Step>, items: &[Control]) -> Result<Vec<Step>> {
    if !(1..=6).contains(&steps.len()) {
        return Err(BAD);
    }
    for (n, step) in steps.iter().enumerate() {
        let item = items.get(step.index).ok_or(BAD)?;
        if steps[..n].iter().any(|s| s.index == step.index) {
            return Err(BAD);
        }
        if find(items, item.kind, &item.label)? != step.index {
            return Err(MISSING);
        }
        match (&step.action, item.kind) {
            (Action::Fill(s), Kind::Field) if safe(s) => {}
            (Action::Set(_), Kind::Toggle) | (Action::Select, Kind::Choice) => {}
            (Action::Click(_), Kind::Button) if n + 1 == steps.len() => {}
            (Action::Press(s), Kind::Button) if safe(s) && n + 1 == steps.len() => {}
            _ => return Err(BAD),
        }
    }
    Ok(steps)
}

fn decode(raw: &str, items: &[Control], values: &[&str]) -> Result<Vec<Step>> {
    let data: Value = serde_json::from_str(raw).map_err(|_| BAD)?;
    let mut steps = vec![];
    for entry in data.as_array().ok_or(BAD)? {
        let id = entry
            .as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .ok_or(BAD)?;
        let index = id / 10;
        let op = id % 10;
        let action = match op {
            0 => Action::Set(false),
            1 => Action::Set(true),
            2 => Action::Select,
            9 => Action::Click(vec![]),
            3..=8 => Action::Fill((*values.get(op - 3).ok_or(BAD)?).to_owned()),
            _ => return Err(BAD),
        };
        steps.push(Step { index, action });
    }
    validate(steps, items)
}

// Exact labels avoid a model call. Unresolved phrasing is left to the
// constrained planner. Never split a quoted text value into more actions.
fn natural(goal: &str, items: &[Control]) -> Result<Option<Vec<Step>>> {
    let lower = goal.trim().trim_end_matches(['.', '!']).to_lowercase();
    let mut parts = lower.split(" rồi ");
    let first = parts.next().unwrap_or("");
    let click_label = |part: &str| -> Option<String> {
        let (verb, arg) = part.split_once(' ')?;
        if !matches!(verb, "nhấn" | "nhan" | "bấm" | "bam" | "click") {
            return None;
        }
        let arg = arg.trim().strip_prefix("vào ").unwrap_or(arg.trim());
        let name = arg.strip_prefix("nút ").unwrap_or(arg).trim_matches('"');
        (safe(name) && !name.contains('"')).then(|| name.to_owned())
    };
    if let Some(label) = click_label(first) {
        let rest = parts
            .map(|v| click_label(v).ok_or(BAD))
            .collect::<Result<Vec<_>>>()?;
        if rest.len() > 5 {
            return Err(BAD);
        }
        if let Ok(index) = find(items, Kind::Button, &label) {
            return Ok(Some(vec![Step {
                index,
                action: Action::Click(rest),
            }]));
        }
        if !rest.is_empty() {
            return Err(MISSING);
        }
    }
    if goal.contains('"') {
        return Ok(None);
    }
    if goal.contains(" rồi ") {
        let mut steps = vec![];
        for part in goal.split(" rồi ") {
            let Some(mut group) = natural(part, items)? else {
                return Ok(None);
            };
            steps.append(&mut group);
        }
        return Ok(Some(steps));
    }
    let Some((verb, arg)) = goal.trim().split_once(' ') else {
        return Ok(None);
    };
    let arg = arg.trim();
    let action = match verb.to_lowercase().as_str() {
        "bật" | "tắt" | "chọn" | "chon" => {
            let (kind, action) = match verb.to_lowercase().as_str() {
                "bật" => (Kind::Toggle, Action::Set(true)),
                "tắt" => (Kind::Toggle, Action::Set(false)),
                _ => (Kind::Choice, Action::Select),
            };
            let Ok(index) = find(items, kind, arg) else {
                return Ok(None);
            };
            Step { index, action }
        }
        "nhập" | "nhap" | "điền" | "gõ" | "type" | "fill" => {
            let (text, label) = arg.rsplit_once(" vào ").unwrap_or((arg, ""));
            let label = label.strip_prefix("ô ").unwrap_or(label);
            Step {
                index: find(items, Kind::Field, label)?,
                action: Action::Fill(text.to_owned()),
            }
        }
        _ => return Ok(None),
    };
    Ok(Some(vec![action]))
}

pub fn build(
    id: usize,
    goal: &str,
    items: &[Control],
    before_model: impl FnOnce() -> Result<()>,
) -> Result<Vec<Step>> {
    if !goal.matches('"').count().is_multiple_of(2) {
        return Err(BAD);
    }
    if let Some(steps) = natural(goal, items)? {
        return validate(steps, items);
    }
    if goal.contains('"')
        && let Some(plan) = direct(goal, items)?
    {
        return validate(plan, items);
    }
    let values: Vec<_> = goal.split('"').skip(1).step_by(2).collect();
    if values.len() > 6 || values.iter().any(|s| !safe(s)) {
        return Err(BAD);
    }
    let intent = goal
        .split('"')
        .step_by(2)
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    let words = format!(
        " {} ",
        intent
            .split(|c: char| !c.is_alphanumeric())
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
    );
    let has = |terms: &[&str]| terms.iter().any(|s| words.contains(&format!(" {s} ")));
    if has(&[
        "đừng", "không", "khong", "dont", "not", "never", "xóa", "gửi",
    ]) {
        return Err(BAD);
    }
    let click = has(&["nhấn", "nhan", "bấm", "bam", "click"]);
    let off = has(&[
        "bỏ đánh dấu",
        "bỏ tích",
        "tắt",
        "tat",
        "disable",
        "uncheck",
        "turn off",
    ]);
    let positive = words.replace("bỏ đánh dấu", "").replace("bỏ tích", "");
    let on = [
        " bật ",
        " bat ",
        " đánh dấu ",
        " tích ",
        " enable ",
        " check ",
        " turn on ",
    ]
    .iter()
    .any(|s| positive.contains(s));
    let fill = has(&["điền", "nhập", "gõ", "viết", "nhap", "dien", "fill", "type"]);
    let select = has(&["chọn", "chon", "select"]);
    if on && off || fill && values.is_empty() {
        return Err(BAD);
    }
    let mut allowed = vec![];
    let mut options = Vec::new();
    for (i, c) in items.iter().enumerate() {
        let mut add = |op: usize, action: &str| {
            allowed.push(i * 10 + op);
            options.push(json!([i * 10 + op, action, c.label]))
        };
        match c.kind {
            Kind::Field if fill => {
                for (n, v) in values.iter().enumerate() {
                    add(3 + n, &format!("nhập {v:?}"))
                }
            }
            Kind::Toggle if off => add(0, "tắt"),
            Kind::Toggle if on => add(1, "bật"),
            Kind::Button if click => add(9, "bấm"),
            Kind::Choice if select => add(2, "chọn"),
            _ => {}
        }
    }
    if options.is_empty() || options.len() > 80 {
        return Err(BAD);
    }
    before_model()?;
    let raw = engine::plan(
        id,
        &json!({"goal":goal,"options":options}).to_string(),
        &allowed,
        live::sample()?,
    )?;
    let steps = decode(&raw, items, &values)?;
    if steps.iter().any(|s| match s.action {
        Action::Set(v) => v != on || !(off || on),
        Action::Select => !select,
        Action::Fill(_) => !fill,
        Action::Press(_) => true,
        Action::Click(_) => !click,
    }) || click != steps.iter().any(|s| matches!(s.action, Action::Click(_)))
        || fill != steps.iter().any(|s| matches!(s.action, Action::Fill(_)))
        || (on || off) != steps.iter().any(|s| matches!(s.action, Action::Set(_)))
        || select != steps.iter().any(|s| matches!(s.action, Action::Select))
    {
        return Err(BAD);
    }
    Ok(steps)
}

pub fn describe(items: &[Control], steps: &[Step]) -> String {
    let mut out = String::new();
    for (n, step) in steps.iter().enumerate() {
        let name = &items[step.index].label;
        let line = match &step.action {
            Action::Fill(v) => format!("Nhập {v:?} vào {name:?}"),
            Action::Set(on) => format!("{} {name:?}", if *on { "Bật" } else { "Tắt" }),
            Action::Select => format!("Chọn {name:?}"),
            Action::Click(rest) => {
                let mut msg = format!("Bấm {name:?}");
                for label in rest {
                    msg.push_str(&format!(" → bấm {label:?}"))
                }
                msg
            }
            Action::Press(v) => format!("Nhấn {name:?}, chờ {v:?}"),
        };
        out.push_str(&format!("\n{}. {line}", n + 1));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Vec<Control> {
        vec![
            (Kind::Field, "Tên"),
            (Kind::Toggle, "Ghi nhớ"),
            (Kind::Button, "Xem"),
        ]
        .into_iter()
        .map(|(kind, name)| Control {
            kind,
            label: name.into(),
        })
        .collect()
    }
    #[test]
    fn plain_commands() {
        let combo = build(
            0,
            "nhập An vào ô Tên rồi bật Ghi nhớ rồi bấm Xem",
            &sample(),
            || Err(BAD),
        )
        .unwrap();
        assert_eq!(combo.len(), 3);
        let steps = build(0, "bấm nút Xem rồi bấm Tiếp", &sample(), || {
            Err(BAD)
        })
        .unwrap();
        assert_eq!(steps[0].action, Action::Click(vec!["tiếp".into()]));
        assert_eq!(
            build(0, "nhập An vào ô Tên", &sample(), || Err(BAD)).unwrap()[0].action,
            Action::Fill("An".into())
        );
        assert!(build(0, "bấm Xem rồi bấm Tiếp rồi xóa", &sample(), || Err(BAD)).is_err());
        assert!(build(0, "đừng bấm Xem", &sample(), || Err(BAD)).is_err());
    }
    #[test]
    fn multi_step() {
        let steps = build(
            0,
            "nhập \"A rồi B\" vào \"Tên\" rồi bật \"Ghi nhớ\" rồi nhấn \"Xem\" chờ \"Xong\"",
            &sample(),
            || Ok(()),
        )
        .unwrap();
        assert_eq!(steps.len(), 3);
        assert_eq!(steps[0].action, Action::Fill("A rồi B".into()));
        assert_eq!(steps[1].action, Action::Set(true));
    }
    #[test]
    fn refuse_ambiguous_or_unsafe() {
        let mut items = sample();
        items.push(items[0].clone());
        for s in [
            "nhập \"abc\"",
            "nhập \"abc\" vào \"Tên\"",
            "bật \"Ghi nhớ\" rồi tắt \"Ghi nhớ\"",
            "nhập \"a\nb\"",
            "nhập \"x",
            "nhấn \"Xem\" chờ \"Xong\" rồi bật \"Ghi nhớ\"",
        ] {
            assert!(build(0, s, &items, || Err(BAD)).is_err(), "{s}");
        }
    }
    #[test]
    fn model_cannot_invent_text_or_buttons() {
        for raw in [
            "[]",
            "[11,11]",
            "[99]",
            "[1]",
            "[23]",
            "[4]",
            "[true]",
            "{\"cmd\":\"x\"}",
            "[3,11,3]",
        ] {
            assert!(decode(raw, &sample(), &["Xin chào"]).is_err());
        }
        assert_eq!(decode("[3,11]", &sample(), &["Xin chào"]).unwrap().len(), 2);
    }
}
