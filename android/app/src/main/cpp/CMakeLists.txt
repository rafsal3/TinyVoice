cmake_minimum_required(VERSION 3.22.1)
project(tinyvoice_jni C)

if(ANDROID_ABI STREQUAL "arm64-v8a")
    set(RUST_TARGET "aarch64-linux-android")
elseif(ANDROID_ABI STREQUAL "x86_64")
    set(RUST_TARGET "x86_64-linux-android")
else()
    message(FATAL_ERROR "Unsupported ANDROID_ABI: ${ANDROID_ABI}")
endif()

set(JNI_CRATE_DIR "${CMAKE_CURRENT_SOURCE_DIR}/../../../../../core/tinyvoice-jni")
set(RUST_LIB "${JNI_CRATE_DIR}/target/${RUST_TARGET}/release/libtinyvoice_core_ffi.a")

if(NOT EXISTS "${RUST_LIB}")
    message(FATAL_ERROR "Missing Rust staticlib at ${RUST_LIB}. Build tinyvoice-jni for ${RUST_TARGET} first.")
endif()

add_library(tinyvoice_core_ffi STATIC IMPORTED)
set_target_properties(tinyvoice_core_ffi PROPERTIES IMPORTED_LOCATION "${RUST_LIB}")

add_library(tinyvoice_jni SHARED tinyvoice_jni.c)
target_include_directories(tinyvoice_jni PRIVATE "${JNI_CRATE_DIR}/include")
target_compile_options(tinyvoice_jni PRIVATE -Wall -Wextra -Werror -O2)
target_link_libraries(tinyvoice_jni
    tinyvoice_core_ffi
    log
    dl
    m
)
