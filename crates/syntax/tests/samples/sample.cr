# 図形
require "http"

@[Link("m")]
class Circle < Shape
  getter radius : Float64

  def initialize(@radius, @name = "無し", kind : Symbol = :round)
  end

  def area? : Bool
    [1, 2].each { |i| puts "日本 #{i + @radius} と #{"内"}\n" }
    name =~ /a"b/i
    words = %w(one two)
    text = <<-EOS
      長い "文" #{radius}
      EOS
    return nil if area > 1.5f64
    0...10
  end
end
