# CASE b08  -  a test suite fails in checkPhase.
# Probes phase attribution: nix says "build failed"; the operator needs to
# know it BUILT fine and the TESTS failed, which changes what they do next.
{ pkgs, ... }:
pkgs.stdenv.mkDerivation {
  pname = "b08-check-phase";
  version = "0.1.0";
  dontUnpack = true;
  doCheck = true;

  buildPhase = ''
    runHook preBuild
    echo "compiling 42 modules"
    echo "ok" > artifact
    runHook postBuild
  '';

  checkPhase = ''
    runHook preCheck
    echo "running 3 tests"
    echo "test config::parses_minimal ............ ok"
    echo "test config::rejects_bad_port .......... FAILED"
    echo "test config::roundtrips ................ ok"
    echo ""
    echo "failures:"
    echo "    config::rejects_bad_port"
    echo "      assertion failed: port <= 65535"
    echo "      left:  99999"
    echo "      right: 65535"
    echo ""
    echo "test result: FAILED. 2 passed; 1 failed"
    exit 1
  '';

  installPhase = ''
    runHook preInstall
    mkdir -p $out
    cp artifact $out/
    runHook postInstall
  '';
}
