# CASE p03  -  package with known vulnerabilities.
{ pkgs, ... }:
pkgs.runCommand "p03-insecure"
  {
    meta = {
      knownVulnerabilities = [
        "CVE-2026-00000: lab-only placeholder vulnerability"
        "CVE-2026-00001: second placeholder, to see list rendering"
      ];
      description = "a deliberately insecure lab package";
    };
  }
  ''
    touch $out
  ''
