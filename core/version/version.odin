// Engine version constants, platform-neutral; the single source for what `locus_version` reports.
package version

MAJOR :: 0
MINOR :: 0
PATCH :: 1

// Packed as major*10000 + minor*100 + patch so a host can compare versions as one integer.
packed :: proc "contextless" () -> u32 {
	return MAJOR * 10000 + MINOR * 100 + PATCH
}
