---
status: todo
priority: P1
milestone: alpha
area: Native
tags: [native, references, unions, records]
---

# Read boxed union alternatives through narrower native references

[Exclude the absent and string alternatives](../reviews/repros/alpha-projections/narrow-box.fa) from a borrowed slot. Both checks accept this program at `8cf0cddbc`. Bun and Node print 3. Native O0 and O3 print the hidden field 9. [Test the declared record instead](../reviews/repros/alpha-projections/narrow-test.fa) and native takes the string arm, printing 11. Moving the extra field after the public one fixes only the first result.

Test the actual [union alternative](../../documentation/types/unions.md) through the [declared reference](../../documentation/advanced/structural-typing.md#copying-narrows-referencing-does-not). Read and update the correct field in the stored record. Preserve the tag and lifetime of the owner. Check both guard orders, two wider record shapes mapping to one declared alternative, matching layouts, grouped accesses, nested fields, methods, writes and destruction. The string and absent inputs must keep printing 11 and 7 respectively.

This case has no stored conversion. Compare [named union conversions](Convert%20named%20union%20members%20to%20structural%20alternatives%20on%20native.md) and [inline optional reads](Lower%20native%20field%20reads%20through%20narrower%20structural%20references.md).

[Compare a record from a boxed field](../reviews/repros/alpha-projections/boxed-equality.fa) with another record sharing just its public field. Both checker paths pass at `8cf0cddbc`. Both native builds fail. Require 3 when comparison becomes available. Check the string and absent controls too. Verify this case together with [whole record observations](Observe%20borrowed%20native%20records%20through%20their%20checked%20type.md) so that fixing the build cannot expose an incorrect read.
