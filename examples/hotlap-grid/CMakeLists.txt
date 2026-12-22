cmake_minimum_required(VERSION 3.24)
project(HotlapGrid LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)
if(MSVC)
    add_compile_options(/utf-8)
endif()
if(WIN32)
    add_compile_definitions(NOMINMAX)
endif()

include(FetchContent)
FetchContent_Declare(httplib
    URL https://codeload.github.com/yhirose/cpp-httplib/tar.gz/refs/tags/v0.69.0
    URL_HASH SHA256=b3c60c5bc4c86dfa5b84281229d31c5ac975bc1b99707104fa912f9982e342f1
    SOURCE_SUBDIR hotlap-headers-only)
FetchContent_Declare(json
    URL https://codeload.github.com/nlohmann/json/tar.gz/refs/tags/v3.12.0
    URL_HASH SHA256=4b92eb0c06d10683f7447ce9406cb97cd4b453be18d7279320f7b2f025c10187
    SOURCE_SUBDIR hotlap-headers-only)
FetchContent_MakeAvailable(httplib json)

find_package(OpenSSL 3 REQUIRED)
find_package(Threads REQUIRED)
find_package(ZLIB REQUIRED)

add_library(hotlap-http INTERFACE)
target_include_directories(hotlap-http SYSTEM INTERFACE ${httplib_SOURCE_DIR} ${json_SOURCE_DIR}/single_include)
target_compile_definitions(hotlap-http INTERFACE CPPHTTPLIB_OPENSSL_SUPPORT CPPHTTPLIB_ZLIB_SUPPORT
    CPPHTTPLIB_THREAD_POOL_COUNT=4 CPPHTTPLIB_THREAD_POOL_MAX_COUNT=4)
target_link_libraries(hotlap-http INTERFACE OpenSSL::SSL OpenSSL::Crypto Threads::Threads ZLIB::ZLIB)
if(APPLE)
    find_library(HOTLAP_SECURITY Security REQUIRED)
    find_library(HOTLAP_CORE_FOUNDATION CoreFoundation REQUIRED)
    target_link_libraries(hotlap-http INTERFACE "${HOTLAP_SECURITY}" "${HOTLAP_CORE_FOUNDATION}")
elseif(WIN32)
    target_link_libraries(hotlap-http INTERFACE ws2_32 crypt32)
endif()

add_library(hotlap-common common/src/validate.cpp common/src/digest.cpp)
target_include_directories(hotlap-common PUBLIC common/include)
target_link_libraries(hotlap-common PUBLIC OpenSSL::Crypto)

add_library(hotlap-watch watcher/src/scan.cpp)
target_include_directories(hotlap-watch PUBLIC watcher/include)
target_link_libraries(hotlap-watch PUBLIC hotlap-common Threads::Threads)

add_executable(hotlap-watcher watcher/src/main.cpp watcher/src/dashboard.cpp)
target_link_libraries(hotlap-watcher PRIVATE hotlap-watch hotlap-http)
if(MINGW)
    target_link_options(hotlap-watcher PRIVATE -municode)
endif()

option(HOTLAP_BUILD_SERVER "Build the PostgreSQL server and FuRy interop tool" ON)
if(HOTLAP_BUILD_SERVER)
    get_filename_component(fury_root "${CMAKE_CURRENT_SOURCE_DIR}/../.." ABSOLUTE)
    set(FURY_NATIVE_DIR "${fury_root}/target/release" CACHE PATH "Directory with the compiled fury-ffi library")
    find_library(FURY_NATIVE_LIBRARY NAMES fury_ffi PATHS "${FURY_NATIVE_DIR}" NO_DEFAULT_PATH REQUIRED)
    find_library(FURY_POSTGRES_LIBRARY NAMES fury_postgres_ffi PATHS "${FURY_NATIVE_DIR}" NO_DEFAULT_PATH REQUIRED)
    add_library(fury-postgres-native INTERFACE)
    target_include_directories(fury-postgres-native INTERFACE
        "${fury_root}/fury-cpp/include" "${fury_root}/fury-ffi/include" "${fury_root}/fury-postgres/ffi/include")
    target_link_libraries(fury-postgres-native INTERFACE "${FURY_POSTGRES_LIBRARY}")

    add_library(fury-native INTERFACE)
    target_include_directories(fury-native INTERFACE "${fury_root}/fury-cpp/include" "${fury_root}/fury-ffi/include")
    target_link_libraries(fury-native INTERFACE "${FURY_NATIVE_LIBRARY}")

    add_executable(hotlap-server
        server/src/main.cpp server/src/config.cpp server/src/store.cpp
        server/src/http.cpp server/src/steam.cpp server/src/ghosts.cpp)
    target_include_directories(hotlap-server PRIVATE server/include)
    target_link_libraries(hotlap-server PRIVATE hotlap-http hotlap-common fury-postgres-native)

    add_executable(hotlap-fury-relay interop/cpp/main.cpp)
    target_link_libraries(hotlap-fury-relay PRIVATE fury-native)
endif()

include(CTest)
if(BUILD_TESTING)
    add_executable(hotlap-contract tests/contract.cpp)
    target_link_libraries(hotlap-contract PRIVATE hotlap-watch)
    add_test(NAME hotlap-contract COMMAND hotlap-contract)
endif()
