#pragma once

#include <filesystem>
#include <stdexcept>
#include <string>

namespace hotlap {
class HttpError : public std::runtime_error {
public:
    HttpError(int code, const char* message) : std::runtime_error(message), status(code) {}
    int status;
};

struct Config {
    std::string origin;
    std::string host;
    std::string database;
    std::filesystem::path web;
    std::filesystem::path ghosts;
    int port;
    bool secure;
    static Config read();
};
}
