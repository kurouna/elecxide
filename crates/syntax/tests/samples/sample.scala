// 注釈
package app
import scala.math.max
trait Shape { def area: Double }
class Circle(radius: Int) extends Shape {
  def area: Double = max(radius, 1.5)
}
object Main {
  val greeting = "日本"
  def main(args: Array[String]): Unit = if (greeting == null) println(true)
}
