// Phase 8c: the C++ runtime (libc++ / libc++abi / libunwind on musl): what
// reSID and VICE's C++ parts rely on, plus exceptions and iostreams.
#include <algorithm>
#include <chrono>
#include <cmath>
#include <fstream>
#include <functional>
#include <iostream>
#include <map>
#include <memory>
#include <sstream>
#include <stdexcept>
#include <string>
#include <typeinfo>
#include <unordered_map>
#include <vector>

// Static initialisation must run before main.
struct Registry {
    std::vector<std::string> names;
    Registry() { names.push_back("constructed before main"); }
    ~Registry() { std::cout << "global destructor runs at exit\n"; }
};
static Registry registry;

struct Shape {
    virtual ~Shape() = default;
    virtual double area() const = 0;
    virtual std::string name() const { return "shape"; }
};
struct Circle : Shape {
    double r;
    explicit Circle(double r) : r(r) {}
    double area() const override { return M_PI * r * r; }
    std::string name() const override { return "circle"; }
};
struct Square : Shape {
    double s;
    explicit Square(double s) : s(s) {}
    double area() const override { return s * s; }
};

template <typename T> T clampsum(const std::vector<T> &v, T lo, T hi) {
    T s{};
    for (auto x : v) s += std::clamp(x, lo, hi);
    return s;
}

static int depth(int n) {
    if (n == 0) throw std::runtime_error("bottom reached");
    return depth(n - 1) + 1;
}

int main(int argc, char **argv) {
    std::cout << registry.names.front() << "\n";

    std::vector<std::unique_ptr<Shape>> shapes;
    shapes.push_back(std::make_unique<Circle>(2.0));
    shapes.push_back(std::make_unique<Square>(3.0));
    for (auto &s : shapes) std::cout << s->name() << " area " << s->area() << "\n";
    std::cout << "dynamic_cast to Circle: " << (dynamic_cast<Circle *>(shapes[0].get()) != nullptr) << " "
              << (dynamic_cast<Circle *>(shapes[1].get()) != nullptr) << "\n";
    const Shape &first = *shapes[0];
    std::cout << "typeid: " << (typeid(first) == typeid(Circle)) << "\n";

    // Exceptions through several frames, and standard ones.
    try {
        depth(20);
    } catch (const std::exception &e) {
        std::cout << "caught: " << e.what() << "\n";
    }
    try {
        std::vector<int> v(3);
        (void)v.at(10);
    } catch (const std::out_of_range &) {
        std::cout << "caught out_of_range\n";
    }
    try {
        throw 42;
    } catch (int x) {
        std::cout << "caught int " << x << "\n";
    }

    // Containers and algorithms.
    std::map<std::string, int> m{{"kernal", 8192}, {"basic", 8192}, {"chargen", 4096}};
    for (auto &[k, v] : m) std::cout << k << "=" << v << " ";
    std::cout << "\n";
    std::unordered_map<int, std::string> um;
    for (int i = 0; i < 1000; i++) um[i * 7] = std::to_string(i);
    std::cout << "unordered_map size " << um.size() << ", um[693]=" << um[693] << "\n";
    std::vector<int> v{5, 3, 9, 1, 7};
    std::sort(v.begin(), v.end(), std::greater<int>());
    for (int x : v) std::cout << x << " ";
    std::cout << "\n";
    std::cout << "clampsum " << clampsum<int>({1, 50, -5, 20}, 0, 10) << "\n";
    std::function<int(int)> f = [k = 3](int x) { return x * k; };
    std::cout << "lambda " << f(14) << "\n";

    // Strings and streams.
    std::ostringstream os;
    os << std::hex << 0xC64 << std::dec << " " << 3.25 << " " << std::string(3, '*');
    std::cout << "ostringstream: " << os.str() << "\n";
    std::istringstream is("12 34.5 word");
    int a; double b; std::string w;
    is >> a >> b >> w;
    std::cout << "istringstream: " << a << " " << b << " " << w << "\n";
    std::cout << "sqrt(2)=" << std::sqrt(2.0) << " pow=" << std::pow(2.0, 10) << "\n";

    // fstream on the writable scratch directory (as reSID's debug output does).
    if (argc > 1) {
        std::string path = std::string(argv[1]) + "/cxx-test.txt";
        {
            std::ofstream out(path, std::ios::out | std::ios::trunc);
            out << "first line\n" << 64 << " " << 1541 << "\n";
        }
        std::ifstream in(path);
        std::string line;
        std::getline(in, line);
        int x, y;
        in >> x >> y;
        std::cout << "fstream: '" << line << "' " << x + y << "\n";
        std::remove(path.c_str());
    }

    auto t0 = std::chrono::steady_clock::now();
    auto t1 = std::chrono::steady_clock::now();
    std::cout << "steady_clock monotonic: " << (t1 >= t0) << "\n";
    std::cerr << "cerr works\n";
    return 0;
}
