cmake_minimum_required(VERSION 3.22)
project(Noteflow LANGUAGES CXX)
set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
find_package(Qt6 6.12.0 EXACT REQUIRED COMPONENTS Core Gui Qml Quick QuickControls2 Network)
qt_standard_project_setup(REQUIRES 6.12)
set(NOTEFLOW_CLI "" CACHE FILEPATH "Reviewed Rust executable")
if(NOT IS_ABSOLUTE "${NOTEFLOW_CLI}" OR NOT EXISTS "${NOTEFLOW_CLI}")
  message(FATAL_ERROR "Build Rust first and provide NOTEFLOW_CLI")
endif()
qt_add_executable(noteflow-desktop main.cpp Activation.h)
qt_add_resources(noteflow-desktop "noteflow_ui" PREFIX "/" FILES Main.qml Masonry.qml NotePalette.qml NoteTile.qml StickyWindow.qml)
target_link_libraries(noteflow-desktop PRIVATE Qt6::Core Qt6::Gui Qt6::Qml Qt6::Quick Qt6::QuickControls2 Qt6::Network)
add_custom_command(TARGET noteflow-desktop POST_BUILD
 COMMAND "${CMAKE_COMMAND}" -E copy_if_different "${NOTEFLOW_CLI}" "$<TARGET_FILE_DIR:noteflow-desktop>/noteflow")

# Keep the adjacent CLI current even when only Rust sources changed and
# the native executable did not relink. The existing POST_BUILD also covers
# explicit desktop-only target builds after relinking.
add_custom_target(noteflow-core-copy ALL
 COMMAND "${CMAKE_COMMAND}" -E copy_if_different "${NOTEFLOW_CLI}" "$<TARGET_FILE_DIR:noteflow-desktop>/noteflow"
 DEPENDS noteflow-desktop "${NOTEFLOW_CLI}"
 VERBATIM)
