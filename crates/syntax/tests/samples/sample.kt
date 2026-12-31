// 注釈
package app
import kotlin.math.max

/* まとめ */
class Circle(val radius: Int) : Shape() {
    override fun area(): Double = max(radius, 1.5)
    companion object {
        const val LIMIT = 10
    }
}

object Registry { fun find(key: String) = null }

interface Shape

typealias Name = String

fun main() {
    val greeting = "日本 ${name}\n"
    if (greeting != "") return
    println(true)
}
