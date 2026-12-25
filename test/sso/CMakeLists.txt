cmake_minimum_required(VERSION 3.22)
project(DeskSsoTests LANGUAGES CXX)
set(CMAKE_CXX_STANDARD 17)
set(CMAKE_AUTOMOC ON)
find_package(Qt6 REQUIRED COMPONENTS Core Test Network)
add_executable(sso_test sso_test.cpp
    ../../QuickDesk/src/manager/SsoLoginFlow.cpp
    ../../QuickDesk/src/manager/SsoLoginFlow.h)
target_include_directories(sso_test PRIVATE ../../QuickDesk/src/manager)
target_link_libraries(sso_test PRIVATE Qt6::Core Qt6::Test Qt6::Network)
if(WIN32)
    target_compile_options(sso_test PRIVATE /utf-8)
endif()
enable_testing()
add_test(NAME sso_login COMMAND sso_test)
if(WIN32)
    set_tests_properties(sso_login PROPERTIES
        ENVIRONMENT_MODIFICATION "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
endif()
