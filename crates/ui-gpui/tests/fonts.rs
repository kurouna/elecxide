//! 組み立てたものに、本物の書体があるか。無いと、窓は開いても文字が出ない。
//!
//! macOS は主スレッドでしか書体を作れないので、試験の枠 (スレッドを分ける) を使わない。

fn main() {
    // 画面なしの方は、Windows では偽物を返す
    let names = gpui_platform::current_platform(false).text_system().all_font_names();
    assert!(!names.is_empty(), "no font: gpui_platform is built without its features");
}
