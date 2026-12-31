// 注釈
package app;
import java.util.List;
public class Circle extends Shape {
    private static final int LIMIT = 10;
    Circle() { super(); }
    @Override
    public double area(int radius) { return Math.max(radius, 1.5); }
    interface Inner { void run(); }
    enum Color { RED }
    String name = "日本";
}
