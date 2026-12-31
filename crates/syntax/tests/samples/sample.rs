// 注釈
use std::fmt;
const LIMIT: u8 = 10;
struct Point { x: u8 }
impl Point {
    fn area(&self) -> f64 { max(self.x, 1.5) }
}
fn main() { let greeting: String = "日本"; if true { println!("{greeting}"); } }
