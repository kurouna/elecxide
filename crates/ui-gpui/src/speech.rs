//! 画面を読み上げるソフトに渡す言葉。

use editor::{Bottom, Frame};
use gpui::accesskit::{Live, Node};
use gpui::{
    App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, LayoutId, Pixels, Role, Style,
    Window,
};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Speech {
    /// どこに打っているか。
    pub place: String,
    /// カーソルのある段。
    pub line: String,
    /// 変わったら読み上げる知らせ。候補を選んでいる間は、選んだもの。
    pub note: String,
}

impl Speech {
    pub fn of(frame: &Frame) -> Self {
        match &frame.bottom {
            Bottom::Prompt { label, input, notice, popup, .. } => {
                let selected = popup.selected.and_then(|n| popup.items.get(n));
                let note = notice.as_ref().or(selected).cloned().unwrap_or_default();
                Self { place: label.trim().into(), line: input.text.clone(), note }
            }
            Bottom::Echo(echo) => {
                let active = frame.windows.iter().find(|w| w.is_active);
                let line = active.and_then(|w| Some(w.rows.get(w.cursor?.row)?.text.clone()));
                let place = active.map(|w| w.mode_line.name.as_str()).unwrap_or_default();
                let place = Some(place).filter(|place| !place.is_empty());
                let notice = frame.notice.iter().filter(|n| n.is_spoken).map(|n| n.text.as_str());
                Self {
                    place: place.into_iter().chain(notice).collect::<Vec<_>>().join(", "),
                    line: line.unwrap_or_default(),
                    note: echo.clone(),
                }
            }
        }
    }
}

/// `Speech::note` を知らせる、見えない要素。
pub(crate) struct Notice(pub String);

impl Element for Notice {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some("notice".into())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (window.request_layout(Style::default(), [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        (): &mut (),
        _: &mut Window,
        _: &mut App,
    ) {
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        (): &mut (),
        (): &mut (),
        _: &mut Window,
        _: &mut App,
    ) {
    }

    fn a11y_role(&self) -> Option<Role> {
        Some(Role::Status)
    }

    fn write_a11y_info(&self, node: &mut Node) {
        node.set_live(Live::Polite);
        node.set_label(self.0.clone());
    }
}
