# 注釈
require "json"
module App
  class Circle < Shape
    LIMIT = 10
    def area(radius) = radius * 1.5
    def self.find(key)
      return nil if key == :none
      puts "日本 #{@name}"
    end
  end
end
