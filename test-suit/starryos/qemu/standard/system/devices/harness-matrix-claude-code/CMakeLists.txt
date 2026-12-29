cmake_minimum_required(VERSION 3.20)
project(starry_harness_matrix_claude-code C)

set(CMAKE_C_STANDARD 11)
set(CMAKE_C_STANDARD_REQUIRED ON)
set(CMAKE_C_EXTENSIONS OFF)

# The harness-suite matrix runs only where the prebuild stages the musl
# runner + this agent's runtime (x86_64). Other architectures skip the
# build; the runner skips a subcase that installs no binary.
if(CMAKE_C_COMPILER_TARGET MATCHES "x86_64")
    add_executable(harness-matrix-claude-code src/main.c)
    target_compile_definitions(harness-matrix-claude-code
        PRIVATE HARNESS_AGENT="claude-code")
    target_compile_options(harness-matrix-claude-code
        PRIVATE -Wall -Wextra -Werror)
    install(TARGETS harness-matrix-claude-code
        RUNTIME DESTINATION usr/bin/starry-test-suit)
endif()
