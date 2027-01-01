import Foundation

/* 注釈 /* 入れ子 */ の続き */
@MainActor
final class Circle: Shape {
    let radius = 1.5
    var name: String? = nil

    func area(of scale: Double) -> Double {
        return radius * radius * scale // 面積
    }

    func show() {
        print("日本 \(name ?? "無し (\(area(of: 2)))") 後ろ\n", radius)
        let raw = #"そのまま \(x) \#(self.radius)"#
        let long = """
            長い "文" \(raw)
            """
        guard let found = long.first else { return }
    }
}
