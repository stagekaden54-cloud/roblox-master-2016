(set -o igncr) 2>/dev/null && set -o igncr; # comment is needed on Windows to ignore this lines trailing \r

if [ "$(uname)" == "Linux" ]; then
	exit 0
elif [ "$(uname)" != "Darwin" ]; then
	# Windows has a number of compatibility layers with different uname results.
	EXE=.exe
fi

FOLDER=$(dirname $0)
COMPILER="$FOLDER/Rendering/ShaderCompiler/ShaderCompiler$EXE"
if [ "$(uname -s)" = "Darwin" ]; then
	HOST_ARCH=$(uname -m)
	if ! file "$COMPILER" | grep -q "$HOST_ARCH"; then
		if [ -f "$FOLDER/shaders/shaders_glsles.pack" ]; then
			echo "ShaderCompiler is not a native $HOST_ARCH binary; keeping existing shader packs"
			exit 0
		fi
	fi
fi
"$COMPILER" /P $FOLDER/shaders glsl glsl3 glsles glsles3
