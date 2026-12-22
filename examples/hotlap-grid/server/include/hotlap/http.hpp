#pragma once
#include <hotlap/ghosts.hpp>
#include <hotlap/runtime.hpp>
#include <hotlap/store.hpp>
#include <httplib.h>

namespace hotlap {
void mount_http(httplib::Server& server, const Config& config, const Store& store, const Ghosts& ghosts);
}
