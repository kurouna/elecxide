<?php
// 注釈
namespace App;
use App\Base;
interface Shape { function area(); }
class Circle extends Base implements Shape {
    const LIMIT = 10;
    public function area(int $radius) { return max($radius, 1.5); }
}
trait Named { }
function main() {
    $greeting = "日本";
    if ($greeting === null) { echo strlen($greeting); }
}
