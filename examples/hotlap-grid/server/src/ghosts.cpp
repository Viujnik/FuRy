#include <hotlap/digest.hpp>
#include <hotlap/ghosts.hpp>
#include <hotlap/runtime.hpp>
#include <hotlap/validate.hpp>

#include <fstream>
#include <system_error>

#ifdef _WIN32
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#else
#include <fcntl.h>
#include <sys/file.h>
#include <unistd.h>
#endif

namespace hotlap {
namespace fs = std::filesystem;
namespace {
class StagedFile {
public:
    explicit StagedFile(const fs::path& root) : path(root / (".upload-" + random_id())), stream(path, std::ios::binary) {
        if (!stream) throw std::runtime_error("Cannot stage the file");
    }
    ~StagedFile() {
        stream.close();
        std::error_code ignored;
        fs::remove(path, ignored);
    }
    const fs::path path;
    std::ofstream stream;
};

fs::path prepare(fs::path root) {
    if (fs::is_symlink(root)) throw std::invalid_argument("Ghost directory may not be a symlink");
    fs::create_directories(root);
    return root;
}
}

GhostDirectoryLock::GhostDirectoryLock(const fs::path& file) {
#ifdef _WIN32
    file_ = CreateFileW(file.c_str(), GENERIC_WRITE, 0, nullptr, OPEN_ALWAYS, FILE_ATTRIBUTE_NORMAL, nullptr);
    if (file_ == INVALID_HANDLE_VALUE) throw std::runtime_error("Ghost directory is already in use");
#else
    file_ = open(file.c_str(), O_CREAT | O_WRONLY | O_CLOEXEC | O_NOFOLLOW, 0600);
    if (file_ < 0) throw std::runtime_error("Cannot lock ghost directory");
    if (flock(file_, LOCK_EX | LOCK_NB) != 0) {
        close(file_);
        throw std::runtime_error("Ghost directory is already in use");
    }
#endif
}

GhostDirectoryLock::~GhostDirectoryLock() {
#ifdef _WIN32
    CloseHandle(file_);
#else
    close(file_);
#endif
}

Ghosts::Ghosts(fs::path root) : root_(prepare(std::move(root))), lock_(root_ / ".hotlap.lock") {
}

fs::path Ghosts::file(const std::string& digest) const {
    if (!hex_token(digest, 64)) throw std::logic_error("Invalid stored digest");
    return root_ / digest;
}

StoredGhost Ghosts::save(const std::string& extension, const GhostBody& stream) const {
    if (!ghost_extension(extension)) throw HttpError(415, "Выбери файл .ghost или .gh");
    StagedFile staged(root_);
    Digest hash;
    std::size_t written = 0;
    bool too_large = false;
    const auto completed = stream([&](std::string_view bytes) {
        if (bytes.size() > max_ghost_bytes - written) {
            too_large = true;
            return false;
        }
        staged.stream.write(bytes.data(), static_cast<std::streamsize>(bytes.size()));
        if (!staged.stream) throw std::runtime_error("Cannot write the staged file");
        hash.add(bytes);
        written += bytes.size();
        return true;
    });
    if (too_large) throw HttpError(413, "Максимальный размер файла — 16 МиБ");
    if (!completed) throw HttpError(400, "Загрузка файла прервалась");
    if (written == 0) throw HttpError(422, "Файл пуст");
    staged.stream.close();
    if (!staged.stream) throw std::runtime_error("Cannot close the staged file");

    auto digest = hash.finish();
    const auto target = file(digest);
    std::error_code error;
    fs::create_hard_link(staged.path, target, error);
    if (error != std::errc::file_exists && error)
        throw std::system_error(error, "Cannot store the file");
    if (error && !fs::is_regular_file(fs::symlink_status(target))) throw std::runtime_error("Invalid stored file");
    return {std::move(digest), extension, static_cast<std::int64_t>(written)};
}

GhostAudit Ghosts::audit(const std::function<bool(const std::string&)>& retained, bool prune) const {
    GhostAudit result;
    const auto cutoff = fs::file_time_type::clock::now() - std::chrono::hours(24);
    for (const auto& entry : fs::directory_iterator(root_)) {
        if (!fs::is_regular_file(entry.symlink_status())) continue;
        const auto name = entry.path().filename().string();
        if (name.starts_with(".upload-") && hex_token(std::string_view(name).substr(8), 32)) {
            ++result.staging;
        } else if (hex_token(name, 64) && !retained(name)) {
            ++result.unreferenced;
        } else {
            continue;
        }
        if (prune && entry.last_write_time() < cutoff && fs::remove(entry.path())) ++result.removed;
    }
    return result;
}
}
