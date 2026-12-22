#pragma once

#include <filesystem>
#include <compare>
#include <cstdint>
#include <functional>
#include <map>
#include <optional>
#include <string>
#include <vector>

namespace hotlap {
struct WriteTime {
    std::int64_t seconds;
    std::uint32_t nanoseconds;
    auto operator<=>(const WriteTime&) const = default;
};

struct GhostFile {
    std::filesystem::path path;
    WriteTime changed;
    std::uintmax_t size;
    bool operator==(const GhostFile&) const = default;
};

std::string utf8(const std::filesystem::path& path);
std::string extension(const std::filesystem::path& path);
std::optional<GhostFile> describe(const std::filesystem::path& path);

class Watch {
public:
    explicit Watch(std::filesystem::path root) : root_(std::move(root)) {}
    // The first scan is a baseline. Each change needs two matching scans.
    std::vector<GhostFile> scan();
private:
    struct State { GhostFile snapshot; bool reported; };
    std::filesystem::path root_;
    std::map<std::filesystem::path, State> seen_;
    bool started_ = false;
};

struct WatchOptions {
    std::filesystem::path root;
    std::string site;
    int port = 8013;
};
int dashboard(const WatchOptions& options, const std::function<bool()>& running);
}
