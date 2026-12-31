// 注釈
#include <string>
namespace app {
class Shape : public Base {
public:
    Shape();
    virtual double area() const { return 1.5; }
    int size;
};
template <typename T> T largest(T a, T b) { return a > b ? a : b; }
}
double app::Shape::edge() { auto s = std::string("日本"); return nullptr; }
