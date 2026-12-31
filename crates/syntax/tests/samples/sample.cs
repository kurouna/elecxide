// 注釈
using System;
namespace App {
    public interface IShape { double Area(); }
    public class Circle : IShape {
        public string Name { get; set; }
        public Circle() { }
        public double Area() { return Math.Max(1, 2); }
    }
    enum Color { Red }
    record Point(int X);
}
var s = "日本";
