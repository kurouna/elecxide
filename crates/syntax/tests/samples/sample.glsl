// 注釈
#version 330
uniform vec3 color;
void main() {
    float x = max(1.0, 2.0);
    if (x > 1.0) { gl_FragColor = vec4(color, x); }
}
