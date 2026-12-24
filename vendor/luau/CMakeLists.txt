# Minimal CMake build for the vendored Luau Analysis library.
# Only the parts Mint's language server needs are built:
# Common, Ast, Bytecode, Compiler, Config, VM and Analysis.
# The source is Luau c0e346edd89066b44dca174c9f54ce84c746a540 (MIT);
# see LICENSE.txt.
cmake_minimum_required(VERSION 3.10)
project(LuauMint LANGUAGES CXX C)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

function(add_luau_library name)
    file(GLOB sources CONFIGURE_DEPENDS "${CMAKE_CURRENT_SOURCE_DIR}/${name}/src/*.cpp")
    add_library(Luau.${name} STATIC ${sources})
    target_include_directories(Luau.${name} PUBLIC "${CMAKE_CURRENT_SOURCE_DIR}/${name}/include")
endfunction()

add_luau_library(Common)
add_luau_library(Ast)
add_luau_library(Bytecode)
add_luau_library(Compiler)
add_luau_library(Config)
add_luau_library(VM)
add_luau_library(Analysis)

target_link_libraries(Luau.Ast PUBLIC Luau.Common)
target_link_libraries(Luau.Bytecode PUBLIC Luau.Common)
target_link_libraries(Luau.Compiler PUBLIC Luau.Ast Luau.Bytecode)
target_link_libraries(Luau.Config PUBLIC Luau.Ast)
target_link_libraries(Luau.Config PRIVATE Luau.Compiler Luau.VM)
target_link_libraries(Luau.Analysis PUBLIC Luau.Ast Luau.Config)
target_link_libraries(Luau.Analysis PRIVATE Luau.Compiler Luau.VM)
target_link_libraries(Luau.VM PUBLIC Luau.Common)

# Some Luau sources include VM internal headers (VM/src) directly.
target_include_directories(Luau.VM PUBLIC "${CMAKE_CURRENT_SOURCE_DIR}/VM/src")
target_include_directories(Luau.Compiler PRIVATE "${CMAKE_CURRENT_SOURCE_DIR}/VM/src")
target_include_directories(Luau.Config PRIVATE "${CMAKE_CURRENT_SOURCE_DIR}/VM/src")
target_include_directories(Luau.Analysis PRIVATE "${CMAKE_CURRENT_SOURCE_DIR}/VM/src")
