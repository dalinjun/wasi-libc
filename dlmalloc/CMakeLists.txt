# Disable some warnings in this third-party code.
add_compile_options(-Wno-null-pointer-arithmetic -Wno-unused-but-set-variable)

add_object_library(dlmalloc src/dlmalloc.c)
foreach(obj dlmalloc-shared dlmalloc-static)
  target_include_directories(${obj} PRIVATE include)
endforeach()

if (TARGET_TRIPLE STREQUAL "wasm32-wasip3" AND MALLOC STREQUAL "dlmalloc")
  set(metadata ${CMAKE_CURRENT_BINARY_DIR}/page-reclamation-component-type)
  set(wit ${CMAKE_CURRENT_SOURCE_DIR}/page-reclamation.wit)
  add_custom_command(
    OUTPUT ${metadata}
    COMMAND ${wasm_tools} component embed ${wit} --only-custom -o ${metadata}
    DEPENDS wasm-tools ${wit}
    VERBATIM
  )
  add_custom_target(dlmalloc-page-reclamation-metadata DEPENDS ${metadata})
  set_source_files_properties(src/dlmalloc.c PROPERTIES OBJECT_DEPENDS "${metadata}")

  foreach(obj dlmalloc-shared dlmalloc-static)
    add_dependencies(${obj} dlmalloc-page-reclamation-metadata)
    target_compile_definitions(${obj} PRIVATE WASI_PAGE_RECLAMATION_METADATA="${metadata}")
    # Assemble the component-type section now. The installed archive must not
    # depend on the metadata file being available at the application link.
    target_compile_options(${obj} PRIVATE -fno-lto)
  endforeach()
endif()
