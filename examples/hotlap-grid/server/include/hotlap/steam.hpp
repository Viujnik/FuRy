#pragma once
#include <hotlap/runtime.hpp>
#include <hotlap/store.hpp>
#include <httplib.h>

namespace hotlap {
std::string cookie(const httplib::Request& request, std::string_view key);
void set_cookie(httplib::Response& response, std::string_view key, std::string_view value,
                int age, const Config& config);
void mount_steam(httplib::Server& server, const Config& config, const Store& store);
}
