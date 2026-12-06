cmake_minimum_required(VERSION 3.22)
project(GoreeCloudSystemManager LANGUAGES CXX)
set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
find_package(Qt6 6.12.0 EXACT REQUIRED COMPONENTS Core Gui Qml Quick QuickControls2)
qt_standard_project_setup(REQUIRES 6.12)
set(GC_SYSTEM_CLI "" CACHE FILEPATH "Exact reviewed native Rust gc-system executable")
if(NOT IS_ABSOLUTE "${GC_SYSTEM_CLI}" OR NOT EXISTS "${GC_SYSTEM_CLI}")
  message(FATAL_ERROR "Build the Rust CLI first and specify GC_SYSTEM_CLI")
endif()
set(GC_SYSTEM_ICON "" CACHE FILEPATH "Exact founder-approved Pulse Frame SVG")
if(NOT IS_ABSOLUTE "${GC_SYSTEM_ICON}" OR NOT EXISTS "${GC_SYSTEM_ICON}")
  message(FATAL_ERROR "Provide the pinned official brand-assets SVG using GC_SYSTEM_ICON")
endif()
file(SHA256 "${GC_SYSTEM_ICON}" GC_SYSTEM_ICON_SHA256)
if(NOT GC_SYSTEM_ICON_SHA256 STREQUAL "3069fb4c7d7d70cf5e0c051a6ad295cf9de180af98290b8c72179e4a5f2e358c")
  message(FATAL_ERROR "Official Pulse Frame source fingerprint mismatch")
endif()
set_source_files_properties("${GC_SYSTEM_ICON}" PROPERTIES QT_RESOURCE_ALIAS "pulse-frame.svg")
qt_add_executable(goreecloud-system-manager main.cpp)
qt_add_resources(goreecloud-system-manager "official_brand" PREFIX "/brand" FILES "${GC_SYSTEM_ICON}")
qt_add_resources(goreecloud-system-manager "system_manager_ui"
  PREFIX "/" FILES Main.qml)
target_link_libraries(goreecloud-system-manager PRIVATE Qt6::Core Qt6::Gui Qt6::Qml Qt6::Quick Qt6::QuickControls2)
# A Rust-only rebuild need not relink the Qt executable. Refresh the
# adjacent payload on every requested GUI build, including explicit target
# builds, and let copy_if_different compare bytes rather than timestamps.
# CMP0112 (NEW with the minimum CMake version above) prevents a reverse
# target dependency from TARGET_FILE_DIR.
add_custom_target(gc-system-adjacent
  COMMAND "${CMAKE_COMMAND}" -E make_directory "$<TARGET_FILE_DIR:goreecloud-system-manager>"
  COMMAND "${CMAKE_COMMAND}" -E copy_if_different "${GC_SYSTEM_CLI}" "$<TARGET_FILE_DIR:goreecloud-system-manager>/gc-system"
  COMMENT "Synchronizing the reviewed adjacent Rust CLI"
  VERBATIM)
add_dependencies(goreecloud-system-manager gc-system-adjacent)
