-- 注釈
module App where
import Data.List (sort)
data Color = Red | Green
class Shape a where
  area :: a -> Double
add :: Int -> Int -> Int
add a b = a + b
greeting = "日本"
find key = if key == 10 then Just 'x' else Nothing
