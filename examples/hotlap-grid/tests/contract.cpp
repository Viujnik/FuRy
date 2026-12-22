#include <hotlap/digest.hpp>
#include <hotlap/validate.hpp>
#include <hotlap/watch.hpp>

#include <filesystem>
#include <fstream>
#include <stdexcept>

namespace {
void require(bool condition) {
    if (!condition) throw std::runtime_error("Hotlap contract assertion failed");
}

struct Sandbox {
    std::filesystem::path path = std::filesystem::temp_directory_path() / ("hotlap-test-" + hotlap::random_id());
    Sandbox() { std::filesystem::create_directory(path); }
    ~Sandbox() { std::error_code ignored; std::filesystem::remove_all(path, ignored); }
};
}

int main() {
    using namespace hotlap;
    require(lap_time("1:24.591") == 84591);
    require(!lap_time("1:60.000") && !lap_time("0:00.001") && !lap_time("1:00.1"));
    require(identifier("ks_monza") && !identifier("../../monza") && !identifier("Monza"));
    require(site_origin("https://hotlap.example") && site_origin("http://127.0.0.1:8011"));
    require(!site_origin("http://hotlap.example") && !site_origin("https://a.com/?next=x"));
    require(sha256("abc") == "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");

    Sandbox dir;
    const auto file = dir.path / "last.GHOST";
    std::ofstream(file) << "old";
    Watch watch(dir.path);
    require(watch.scan().empty());
    std::ofstream(file, std::ios::app) << "new";
    require(watch.scan().empty());
    auto events = watch.scan();
    require(events.size() == 1 && events[0].path == file && events[0].size == 6);
    require(watch.scan().empty());

    std::ofstream(dir.path / "stage.tmp") << "record";
    std::filesystem::rename(dir.path / "stage.tmp", dir.path / "another.ghost");
    require(watch.scan().empty());
    require(watch.scan().size() == 1);
    std::ofstream(dir.path / "no-data.gh");
    require(watch.scan().empty() && watch.scan().empty());
}
