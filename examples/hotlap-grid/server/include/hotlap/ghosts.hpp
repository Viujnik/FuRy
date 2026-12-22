#pragma once
#include <hotlap/models.hpp>
#include <filesystem>
#include <functional>
#include <string_view>

namespace hotlap {
// A body source calls its sink for each chunk and stops after the sink returns false.
using GhostBody = std::function<bool(const std::function<bool(std::string_view)>&)>;

class GhostDirectoryLock {
public:
    explicit GhostDirectoryLock(const std::filesystem::path& file);
    ~GhostDirectoryLock();
    GhostDirectoryLock(const GhostDirectoryLock&) = delete;
    GhostDirectoryLock& operator=(const GhostDirectoryLock&) = delete;
private:
#ifdef _WIN32
    void* file_ = nullptr;
#else
    int file_ = -1;
#endif
};

struct GhostAudit {
    std::size_t unreferenced = 0;
    std::size_t staging = 0;
    std::size_t removed = 0;
};

class Ghosts {
public:
    explicit Ghosts(std::filesystem::path root);
    StoredGhost save(const std::string& extension, const GhostBody& stream) const;
    std::filesystem::path file(const std::string& digest) const;
    GhostAudit audit(const std::function<bool(const std::string&)>& retained, bool prune) const;
private:
    std::filesystem::path root_;
    GhostDirectoryLock lock_;
};
}
