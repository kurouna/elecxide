// 注釈
package main

import "fmt"

type Point struct{ X int }

type Shape interface{ Area() float64 }

const Limit = 10

func (p *Point) Area() float64 { return 1.5 }

func main() {
	for i := range 3 {
		fmt.Println("日本", i, nil)
	}
}
