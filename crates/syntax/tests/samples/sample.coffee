# 図形
###
複数の行 "
###
class Circle extends Shape
  constructor: (@radius, name = '無し') ->
    super()
  area: -> Math.PI * @radius ** 2
  show: (items) =>
    console.log "日本 #{item.name ? "内"} 後\n" for item in items when item isnt null
    found = name.match /a"b/i
    half = @radius / 2 / 1.5
    text = """
      長い "文" #{half}
      """
    return unless found
Circle::scale = -> 1
