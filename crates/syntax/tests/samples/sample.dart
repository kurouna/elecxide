// 注釈
import 'dart:math';

class Circle extends Shape {
  final int radius;
  Circle(this.radius);
  double area() { return 1.5; }
}

enum Color { red }

mixin Named { String get name; }

void main() {
  var greeting = '日本';
  if (greeting == null) return;
  print(area(true));
}
