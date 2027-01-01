//! 分け方を書き残す形。ペインに何を見せるかは、書く側と読む側が決める。

use serde_json::{Map, Value, json};

use crate::window::layout::{Axis, Content, Layout, Weight, WindowId};

const AXES: [(Axis, &str); 2] = [(Axis::Row, "row"), (Axis::Column, "column")];

impl Layout {
    /// `pane` は、ペインに見せているものを書く。
    pub(crate) fn write(&self, pane: &impl Fn(WindowId) -> Map<String, Value>) -> Value {
        let mut map = match &self.content {
            Content::Window(id) => pane(*id),
            Content::Split(axis, children) => {
                let children: Value = children.iter().map(|c| c.write(pane)).collect();
                let name = AXES.into_iter().find(|(a, _)| a == axis);
                name.map(|(_, name)| (name.to_owned(), children)).into_iter().collect()
            }
        };
        map.insert("weight".into(), json!(self.weight.get()));
        Value::Object(map)
    }

    /// `pane` は、ペインに見せるものを読み、そのペインの番号を返す。1 つでも読めなければ `None`。
    pub(crate) fn read(value: &Value, pane: &mut impl FnMut(&Value) -> Option<WindowId>) -> Option<Self> {
        let weight = value.get("weight").and_then(Value::as_f64);
        let weight = weight.map_or(Weight::default(), |weight| Weight::new(weight as f32));
        for (axis, name) in AXES {
            if let Some(children) = value.get(name).and_then(Value::as_array).filter(|c| c.len() > 1) {
                let children = children.iter().map(|c| Self::read(c, pane)).collect::<Option<_>>()?;
                return Some(Self { weight, content: Content::Split(axis, children) });
            }
        }
        Some(Self { weight, content: Content::Window(pane(value)?) })
    }
}
