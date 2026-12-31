/* 注釈 */
#include <stdio.h>
#define LIMIT 10
struct Point { int x; };
enum Color { RED };
typedef struct Point Spot;
static int add(int a, int b) { return a + b; }
int *find(const char *key) {
    if (key) { printf("日本", add(1, 2)); }
    return NULL;
}
