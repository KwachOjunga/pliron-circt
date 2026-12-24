# After detailed routing. ORFS has repaired the antennas by the thickness of the metals in
# the LEF, such as 0.80 um for met3. Magic, which decides at the end, has 0.845 um. With a
# margin of 10%, a wire that is long enough for one is long enough for both.
repair_antennas -iterations 5 -ratio_margin 10
