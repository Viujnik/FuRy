#include <hotlap/validate.hpp>
#include <hotlap/watch.hpp>

#include <algorithm>
#include <system_error>

#ifdef _WIN32
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#else
#include <sys/stat.h>
#endif

namespace hotlap {
namespace fs = std::filesystem;

std::string utf8(const fs::path& path) {
    const auto text = path.u8string();
    return {text.begin(), text.end()};
}

std::string extension(const fs::path& path) {
    auto result = utf8(path.extension());
    for (auto& ch : result) {
        if (ch >= 'A' && ch <= 'Z') ch = static_cast<char>(ch - 'A' + 'a');
    }
    return result;
}

std::optional<GhostFile> describe(const fs::path& path) {
    if (!ghost_extension(extension(path))) return std::nullopt;
#ifdef _WIN32
    WIN32_FILE_ATTRIBUTE_DATA record{};
    if (!GetFileAttributesExW(path.c_str(), GetFileExInfoStandard, &record) ||
        (record.dwFileAttributes & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT)))
        return std::nullopt;
    const auto size = (std::uint64_t(record.nFileSizeHigh) << 32) | record.nFileSizeLow;
    const auto ticks = (std::uint64_t(record.ftLastWriteTime.dwHighDateTime) << 32) |
                       record.ftLastWriteTime.dwLowDateTime;
    const WriteTime changed{static_cast<std::int64_t>(ticks / 10'000'000),
                            static_cast<std::uint32_t>((ticks % 10'000'000) * 100)};
#else
    struct stat record{};
    if (lstat(path.c_str(), &record) != 0 || !S_ISREG(record.st_mode) || record.st_size <= 0)
        return std::nullopt;
    const auto size = static_cast<std::uintmax_t>(record.st_size);
#ifdef __APPLE__
    const auto timestamp = record.st_mtimespec;
#else
    const auto timestamp = record.st_mtim;
#endif
    const WriteTime changed{static_cast<std::int64_t>(timestamp.tv_sec),
                            static_cast<std::uint32_t>(timestamp.tv_nsec)};
#endif
    if (size == 0 || size > max_ghost_bytes) return std::nullopt;
    return GhostFile{path, changed, size};
}

std::vector<GhostFile> Watch::scan() {
    std::error_code error;
    fs::recursive_directory_iterator cursor(root_, fs::directory_options::skip_permission_denied, error);
    if (error) return {};
    std::map<fs::path, State> next;
    std::vector<GhostFile> pending;
    for (; cursor != fs::recursive_directory_iterator{}; cursor.increment(error)) {
        if (error) return {};
        if (cursor.depth() >= 4) cursor.disable_recursion_pending();
        const auto candidate = describe(cursor->path());
        if (!candidate) continue;
        if (next.size() >= 4096) throw std::runtime_error("Больше 4096 ghost-файлов. Выбери папку конкретной трассы");
        auto found = seen_.find(candidate->path);
        const auto stable = found != seen_.end() && found->second.snapshot == candidate;
        auto reported = !started_ || (stable && found->second.reported);
        if (!reported && stable) {
            pending.push_back(*candidate);
            reported = true;
        }
        next.emplace(candidate->path, State{*candidate, reported});
    }
    if (error) return {};
    seen_ = std::move(next);
    started_ = true;
    std::ranges::sort(pending, {}, &GhostFile::changed);
    return pending;
}
}
