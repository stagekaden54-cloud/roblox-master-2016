(set -o igncr) 2>/dev/null && set -o igncr; # comment is needed on Windows to ignore this lines trailing \r

if [ "$(uname)" == "Linux" ]; then
	exit 0
elif [ "$(uname)" != "Darwin" ]; then
	# Windows has a number of compatibility layers with different uname results.
	EXE=.exe
fi

FOLDER=$(dirname $0)
COMPILER="$FOLDER/Rendering/ShaderCompiler/ShaderCompiler$EXE"
PACK="$FOLDER/shaders/shaders_glsles.pack"

keep_existing_packs() {
	if [ -f "$PACK" ]; then
		echo "$1; keeping existing shader packs"
		exit 0
	fi
	echo "$1 and no existing shader packs were found" >&2
	exit 1
}

if [ -f "$COMPILER" ]; then
	chmod +x "$COMPILER" 2>/dev/null || true
fi

if [ "$(uname -s)" = "Darwin" ]; then
	HOST_ARCH=$(uname -m)
	if [ ! -x "$COMPILER" ] || ! file "$COMPILER" | grep -q "$HOST_ARCH"; then
		keep_existing_packs "ShaderCompiler is not a runnable native $HOST_ARCH binary"
	fi
fi

if ! "$COMPILER" /P $FOLDER/shaders glsl glsl3 glsles glsles3; then
	keep_existing_packs "ShaderCompiler failed"
fi
