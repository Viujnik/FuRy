#include <hotlap/digest.hpp>
#include <hotlap/validate.hpp>
#include <hotlap/watch.hpp>

#include <array>
#include <chrono>
#include <csignal>
#include <fstream>
#include <iostream>
#include <span>
#include <thread>
#include <vector>

namespace {
volatile std::sig_atomic_t stopping = 0;
void stop(int) { stopping = 1; }

void fingerprint(std::span<const std::filesystem::path> paths) {
    hotlap::Digest revision;
    for (const auto& file : paths) {
        std::ifstream input(file, std::ios::binary);
        if (!input) throw std::runtime_error("Cannot read the selected asset");
        hotlap::Digest digest;
        std::array<char, 32768> chunk;
        while (input.read(chunk.data(), chunk.size()) || input.gcount())
            digest.add({chunk.data(), static_cast<std::size_t>(input.gcount())});
        if (!input.eof() || input.bad()) throw std::runtime_error("Cannot read the selected asset");
        revision.add(digest.finish());
    }
    std::cout << revision.finish() << '\n';
}

int run(std::span<const std::filesystem::path> args) {
    if (args.size() == 3 && args[0] == "--fingerprint") {
        fingerprint(args.subspan(1));
        return 0;
    }
    if (args.size() != 1 && args.size() != 3 && args.size() != 5) {
        std::cerr << "usage: hotlap-watcher GHOST_DIR [--site ORIGIN [--port PORT]]\n"
                     "       hotlap-watcher --fingerprint TRACK_ASSET CAR_ASSET\n";
        return 2;
    }
    hotlap::WatchOptions options;
    options.root = std::filesystem::canonical(args.front());
    if (!std::filesystem::is_directory(options.root))
        throw std::invalid_argument("Choose the Assetto Corsa GhostCar directory");
    if (args.size() >= 3) {
        options.site = hotlap::utf8(args[2]);
        if (args[1] != "--site" || !hotlap::site_origin(options.site))
            throw std::invalid_argument("Expected --site with the exact site origin");
    }
    if (args.size() == 5) {
        const auto port = hotlap::integer(hotlap::utf8(args[4]), 1, 65535);
        if (args[3] != "--port" || !port) throw std::invalid_argument("Expected --port PORT");
        options.port = static_cast<int>(*port);
    }
    std::signal(SIGINT, stop);
    std::signal(SIGTERM, stop);
    if (!options.site.empty())
        return hotlap::dashboard(options, [] { return stopping == 0; });

    hotlap::Watch watch(options.root);
    (void)watch.scan();
    std::cout << "Watching " << hotlap::utf8(options.root) << '\n' << std::flush;
    while (!stopping) {
        std::this_thread::sleep_for(std::chrono::milliseconds(750));
        for (const auto& ghost : watch.scan())
            std::cout << "Ghost ready " << hotlap::utf8(ghost.path) << '\n' << std::flush;
    }
    return 0;
}
}

#ifdef _WIN32
int wmain(int argc, wchar_t** argv) {
#else
int main(int argc, char** argv) {
#endif
    try {
        std::vector<std::filesystem::path> args;
        for (int i = 1; i < argc; ++i) args.emplace_back(argv[i]);
        return run(args);
    } catch (const std::exception& error) {
        std::cerr << "Hotlap Watcher: " << error.what() << '\n';
        return 1;
    }
}
