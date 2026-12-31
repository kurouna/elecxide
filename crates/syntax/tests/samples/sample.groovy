// 注釈
package app
import groovy.json.JsonSlurper

interface Shape { double area() }

class Circle implements Shape {
    static final int LIMIT = 10
    double area() { return Math.max(LIMIT, 1.5) }
}

enum Color { RED, GREEN }

def show(name) {
    println "日本 ${name}"
    if (name == null) return
}

plugins { id 'java' }
dependencies { implementation 'a:b:1.0' }
