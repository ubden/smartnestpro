# SmartNestPro'nun giyotin (panel testeresi) çözücüsü: PackingSolver kitaplığı + küçük bir giriş programı.
# Kullanım: cmake -S . -B yapi -G Ninja -DPACKINGSOLVER=<packingsolver kaynak klasörü> -DCMAKE_BUILD_TYPE=Release
cmake_minimum_required(VERSION 3.28)
project(SnpSaw LANGUAGES C CXX)
set(CMAKE_CXX_STANDARD 14)
set(CMAKE_MSVC_RUNTIME_LIBRARY "MultiThreaded$<$<CONFIG:Debug>:Debug>")
# CLP (EPL) kullanılmaz; doğrusal programlama HiGHS (MIT) ile. Boost, HiGHS ve diğerlerini PackingSolver'ın kendi CMake'i indirir.
set(PACKINGSOLVER_USE_CLP OFF CACHE BOOL "" FORCE)
set(PACKINGSOLVER_USE_HIGHS ON CACHE BOOL "" FORCE)
set(PACKINGSOLVER_BUILD_MAIN OFF CACHE BOOL "" FORCE)
set(PACKINGSOLVER_BUILD_TEST OFF CACHE BOOL "" FORCE)
set(BUILD_TESTING OFF CACHE BOOL "" FORCE)
add_subdirectory(${PACKINGSOLVER} packingsolver EXCLUDE_FROM_ALL)
add_executable(snp-saw main.cpp)
target_link_libraries(snp-saw PRIVATE PackingSolver_rectangleguillotine)
