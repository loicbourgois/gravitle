# Release process


## g batch
we should block if `g batch -da` returns remaining commands to run

this can be based on the output

no need to inspect the return code

`g batch -da` is called by the release script itself (scripts/release.sh)

if g batch itself fails, we should also stop


## final validation
Final validation is done manually via
- http://localhost:82 
- http://localhost:81
