cmake_minimum_required(VERSION 3.20)
project(starry_harness_matrix_fake C)

set(CMAKE_C_STANDARD 11)
set(CMAKE_C_STANDARD_REQUIRED ON)
set(CMAKE_C_EXTENSIONS OFF)

# The harness-suite matrix runs only where the prebuild stages the musl
# runner + this agent's runtime (x86_64). Other architectures skip the
# build; the runner skips a subcase that installs no binary.
if(CMAKE_C_COMPILER_TARGET MATCHES "x86_64")
    add_executable(harness-matrix-fake src/main.c)
    target_compile_definitions(harness-matrix-fake
        PRIVATE HARNESS_AGENT="fake")
    target_compile_options(harness-matrix-fake
        PRIVATE -Wall -Wextra -Werror)
    install(TARGETS harness-matrix-fake
        RUNTIME DESTINATION usr/bin/starry-test-suit)
endif()
