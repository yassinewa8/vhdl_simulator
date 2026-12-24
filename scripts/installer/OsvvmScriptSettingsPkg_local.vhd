-- Our settings for the OSVVM that goes into the installer. OSVVM uses this
-- file, if it is there, instead of generating one. The generated one would
-- store the full path of a folder on the packager's computer.
package body OsvvmScriptSettingsPkg is
  constant OSVVM_HOME_DIRECTORY         : string := "OsvvmLibraries" ;
  -- The app creates this folder before a run (OSVVM_REPORT_DIR in build.rs).
  constant OSVVM_TEMP_OUTPUT_DIRECTORY  : string := "OsvvmTemp_NVC/" ;
  constant OSVVM_BASE_DIRECTORY         : string := "" ;
  constant OSVVM_BUILD_YAML_FILE        : string := "OsvvmTemp_NVC/OsvvmRun.yml" ;
  constant OSVVM_TRANSCRIPT_YAML_FILE   : string := "OsvvmTemp_NVC/OSVVM_transcript.yml" ;
  constant OSVVM_REVISION               : string := "@OSVVM_VERSION@" ;
  constant OSVVM_SETTINGS_REVISION      : string := "@OSVVM_VERSION@" ;
end package body OsvvmScriptSettingsPkg ;
