#include <hotlap/http.hpp>
#include <iostream>

#ifndef _WIN32
#include <sys/stat.h>
#endif

int main(int argc, char** argv) {
#ifndef _WIN32
    umask(0077);
#endif
    try {
        const auto config = hotlap::Config::read();
        const hotlap::Store store(config.database);
        const hotlap::Ghosts ghosts(config.ghosts);
        if (argc > 1) {
            const auto operation = std::string_view(argv[1]);
            if (argc != 2 || (operation != "--audit-files" && operation != "--prune-old-files"))
                throw std::invalid_argument("Expected --audit-files or --prune-old-files");
            const auto audit = ghosts.audit([&](const auto& hash) { return store.references(hash); },
                                            operation == "--prune-old-files");
            std::cout << "Unreferenced " << audit.unreferenced << ", staging " << audit.staging
                      << ", removed " << audit.removed << '\n';
            return 0;
        }
        httplib::Server server;
        hotlap::mount_http(server, config, store, ghosts);
        if (!server.bind_to_port("127.0.0.1", config.port)) {
            std::cerr << "Cannot bind Hotlap Grid to port " << config.port << '\n';
            return 1;
        }
        std::cout << config.origin << '\n' << std::flush;
        return server.listen_after_bind() ? 0 : 1;
    } catch (const std::exception& error) {
        std::cerr << "Hotlap Grid: " << error.what() << '\n';
        return 1;
    }
}
