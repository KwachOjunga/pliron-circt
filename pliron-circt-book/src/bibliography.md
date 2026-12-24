# Bibliography

## Where to start

If you read only one book after this one, make it [[HH]](#hh). It begins where this
book does, and ends with a working RISC-V processor.

## Textbooks

<a id="hh"></a>**[HH]** Sarah L. Harris and David Harris. *Digital Design and Computer
Architecture, RISC-V Edition.* Morgan Kaufmann, 2021. ISBN 978-0-12-820064-3.
[Publisher](https://shop.elsevier.com/books/digital-design-and-computer-architecture-risc-v-edition/harris/978-0-12-820064-3).
Chapters 2 and 3: combinational and sequential logic. Chapter 4: hardware description
languages. Chapter 5: building blocks. Chapters 6 and 7: architecture and
microarchitecture.

<a id="ph"></a>**[PH]** David A. Patterson and John L. Hennessy. *Computer Organization
and Design, RISC-V Edition: The Hardware/Software Interface.* 2nd edition, Morgan
Kaufmann, 2020. ISBN 978-0-12-820331-6.
[Publisher](https://shop.elsevier.com/books/computer-organization-and-design/patterson/978-0-12-820331-6).
Chapter 4: the processor. Appendix A: the basics of logic design.

<a id="wh"></a>**[WH]** Neil H. E. Weste and David Money Harris. *CMOS VLSI Design: A
Circuits and Systems Perspective.* 4th edition, Pearson, 2010. ISBN 978-0-321-54774-3.
[Publisher](https://www.pearson.com/en-us/subject-catalog/p/cmos-vlsi-design-a-circuits-and-systems-perspective/P200000009477/9780321547743).
From transistors to systems. Chapter 11: datapath subsystems.

<a id="dm"></a>**[DM]** Giovanni De Micheli. *Synthesis and Optimization of Digital
Circuits.* McGraw-Hill, 1994. ISBN 0-07-016333-2.
[Author's page](https://si2.epfl.ch/demichel/publications/mcgraw/index.html).
The classic on synthesis: two-level and multiple-level optimization, sequential
optimization and library binding.

<a id="hs"></a>**[HS]** Gary D. Hachtel and Fabio Somenzi. *Logic Synthesis and
Verification Algorithms.* Kluwer, 1996.
[Springer](https://link.springer.com/book/10.1007/b117060).
The mathematics behind optimization and equivalence checking.

<a id="klmh"></a>**[KLMH]** Andrew B. Kahng, Jens Lienig, Igor L. Markov and Jin Hu.
*VLSI Physical Design: From Graph Partitioning to Timing Closure.* 2nd edition,
Springer, 2022. [doi:10.1007/978-3-030-96415-3](https://doi.org/10.1007/978-3-030-96415-3).
Partitioning, placement, routing and timing closure.

<a id="sze"></a>**[Sze]** S. M. Sze, Yiming Li and Kwok K. Ng. *Physics of Semiconductor Devices.* 4th edition, Wiley,
2021. The standard reference for every device in Parts VI and VII.

<a id="ssh"></a>**[SSH]** Ivan Sutherland, Bob Sproull and David Harris. *Logical Effort: Designing Fast CMOS
Circuits.* Morgan Kaufmann, 1999. How to reason about the delay of gates by hand.

## Papers on compilers, logic and arithmetic

<a id="sha38"></a>**[Sha38]** Claude E. Shannon. "A Symbolic Analysis of Relay and
Switching Circuits." *Transactions of the AIEE* 57(12), 1938, pages 713–723.
[doi:10.1109/T-AIEE.1938.5057767](https://doi.org/10.1109/T-AIEE.1938.5057767).
His thesis with the same title is [free at MIT](https://dspace.mit.edu/handle/1721.1/11173).

<a id="wal64"></a>**[Wal64]** C. S. Wallace. "A Suggestion for a Fast Multiplier." *IEEE
Transactions on Electronic Computers* EC-13(1), 1964, pages 14–17.
[Copy at the IEEE history centre](https://ieeemilestones.ethw.org/w/images/2/2a/A_suggestion_for_a_fast_multiplier.pdf).

<a id="ks73"></a>**[KS73]** Peter M. Kogge and Harold S. Stone. "A Parallel Algorithm for
the Efficient Solution of a General Class of Recurrence Equations." *IEEE Transactions on
Computers* C-22(8), 1973, pages 786–793.

<a id="keu87"></a>**[Keu87]** Kurt Keutzer. "DAGON: Technology Binding and Local
Optimization by DAG Matching." *Design Automation Conference (DAC)*, 1987, pages
341–347. [doi:10.1109/DAC.1987.203266](https://doi.org/10.1109/DAC.1987.203266).

<a id="cyt91"></a>**[Cyt91]** Ron Cytron, Jeanne Ferrante, Barry K. Rosen, Mark N. Wegman
and F. Kenneth Zadeck. "Efficiently Computing Static Single Assignment Form and the
Control Dependence Graph." *ACM Transactions on Programming Languages and Systems*
13(4), 1991, pages 451–490. [doi:10.1145/115372.115320](https://doi.org/10.1145/115372.115320).

<a id="bra93"></a>**[Bra93]** Daniel Brand. "Verification of Large Synthesized Designs."
*International Conference on Computer-Aided Design (ICCAD)*, 1993, pages 534–537.
[doi:10.1109/ICCAD.1993.580110](https://doi.org/10.1109/ICCAD.1993.580110).

<a id="cum00"></a>**[Cum00]** Clifford E. Cummings. "Nonblocking Assignments in Verilog
Synthesis, Coding Styles That Kill!" *SNUG San Jose*, 2000.
[Copy at MIT](https://rfsoc.mit.edu/6S965/_static/F24/lectures/CummingsSNUG2000SJ_NBA.pdf).

<a id="kue02"></a>**[Kue02]** Andreas Kuehlmann, Viresh Paruthi, Florian Krohm and Malay K.
Ganai. "Robust Boolean Reasoning for Equivalence Checking and Functional Property
Verification." *IEEE Transactions on Computer-Aided Design* 21(12), 2002, pages 1377–1394.
[doi:10.1109/TCAD.2002.804386](https://doi.org/10.1109/TCAD.2002.804386).

<a id="mis06"></a>**[Mis06]** Alan Mishchenko, Satrajit Chatterjee and Robert K. Brayton.
"DAG-Aware AIG Rewriting: A Fresh Look at Combinational Logic Synthesis." *Design
Automation Conference (DAC)*, 2006, pages 532–535.
[doi:10.1145/1146909.1147048](https://doi.org/10.1145/1146909.1147048).

<a id="abc"></a>**[ABC]** Robert K. Brayton and Alan Mishchenko. "ABC: An Academic
Industrial-Strength Verification Tool." *Computer Aided Verification (CAV)*, 2010, pages
24–40. [doi:10.1007/978-3-642-14295-6_5](https://doi.org/10.1007/978-3-642-14295-6_5).
[Project page](https://people.eecs.berkeley.edu/~alanmi/abc/abc.htm).

<a id="yos"></a>**[Yos]** Clifford Wolf and Johann Glaser. "Yosys: A Free Verilog Synthesis
Suite." *Austrian Workshop on Microelectronics (Austrochip)*, 2013.

<a id="or"></a>**[OR]** Tutu Ajayi and others. "Toward an Open-Source Digital Flow: First
Learnings from the OpenROAD Project." *Design Automation Conference (DAC)*, 2019.
[doi:10.1145/3316781.3326334](https://doi.org/10.1145/3316781.3326334).

<a id="mlir"></a>**[MLIR]** Chris Lattner and others. "MLIR: Scaling Compiler Infrastructure
for Domain Specific Computation." *Code Generation and Optimization (CGO)*, 2021, pages
2–14. [doi:10.1109/CGO51591.2021.9370308](https://doi.org/10.1109/CGO51591.2021.9370308).

## Papers on devices and materials

<a id="bb48"></a>**[BB48]** J. Bardeen and W. H. Brattain. "The Transistor, A Semi-Conductor Triode."
*Physical Review* 74(2), 1948, pages 230–231.
[doi:10.1103/PhysRev.74.230](https://doi.org/10.1103/PhysRev.74.230).

<a id="lan61"></a>**[Lan61]** Rolf Landauer. "Irreversibility and Heat Generation in the Computing Process."
*IBM Journal of Research and Development* 5(3), 1961, pages 183–191.
[doi:10.1147/rd.53.0183](https://doi.org/10.1147/rd.53.0183).

<a id="jos62"></a>**[Jos62]** B. D. Josephson. "Possible New Effects in Superconductive Tunnelling."
*Physics Letters* 1(7), 1962, pages 251–253.
[doi:10.1016/0031-9163(62)91369-0](https://doi.org/10.1016/0031-9163(62)91369-0).

<a id="joh65"></a>**[Joh65]** E. O. Johnson. "Physical Limitations on Frequency and Power Parameters of Transistors."
*IRE International Convention Record* 13, 1965, pages 27–34.
[doi:10.1109/IRECON.1965.1147520](https://doi.org/10.1109/IRECON.1965.1147520).

<a id="den74"></a>**[Den74]** Robert H. Dennard and others. "Design of Ion-Implanted MOSFET's with Very Small Physical Dimensions."
*IEEE Journal of Solid-State Circuits* 9(5), 1974, pages 256–268.
[doi:10.1109/JSSC.1974.1050511](https://doi.org/10.1109/JSSC.1974.1050511).

<a id="mim80"></a>**[Mim80]** Takashi Mimura, S. Hiyamizu, Toshio Fujii and Kazuo Nanbu. "A New Field-Effect Transistor with Selectively Doped GaAs/n-AlGaAs Heterojunctions."
*Japanese Journal of Applied Physics* 19(5), 1980, page L225.
[doi:10.1143/JJAP.19.L225](https://doi.org/10.1143/JJAP.19.L225).

<a id="bal82"></a>**[Bal82]** B. Jayant Baliga. "Semiconductors for High-Voltage, Vertical Channel Field-Effect Transistors."
*Journal of Applied Physics* 53(3), 1982, pages 1759–1764.
[doi:10.1063/1.331646](https://doi.org/10.1063/1.331646).

<a id="ama86"></a>**[Ama86]** H. Amano, N. Sawaki, I. Akasaki and Y. Toyoda. "Metalorganic Vapor Phase Epitaxial Growth of a High Quality GaN Film Using an AlN Buffer Layer."
*Applied Physics Letters* 48(5), 1986, pages 353–355.
[doi:10.1063/1.96549](https://doi.org/10.1063/1.96549).

<a id="sb87"></a>**[SB87]** Richard A. Soref and Brian R. Bennett. "Electrooptical Effects in Silicon."
*IEEE Journal of Quantum Electronics* 23(1), 1987, pages 123–129.
[doi:10.1109/JQE.1987.1073206](https://doi.org/10.1109/JQE.1987.1073206).

<a id="ls91"></a>**[LS91]** K. K. Likharev and V. K. Semenov. "RSFQ Logic/Memory Family: A New Josephson-Junction Technology for Sub-Terahertz-Clock-Frequency Digital Systems."
*IEEE Transactions on Applied Superconductivity* 1(1), 1991, pages 3–28.
[doi:10.1109/77.80745](https://doi.org/10.1109/77.80745).

<a id="kha93"></a>**[Kha93]** M. Asif Khan, A. Bhattarai, J. N. Kuznia and D. T. Olson. "High Electron Mobility Transistor Based on a GaN-AlGaN Heterojunction."
*Applied Physics Letters* 63(9), 1993, pages 1214–1215.
[doi:10.1063/1.109775](https://doi.org/10.1063/1.109775).

<a id="nak94"></a>**[Nak94]** Shuji Nakamura, Takashi Mukai and Masayuki Senoh. "Candela-Class High-Brightness InGaN/AlGaN Double-Heterostructure Blue-Light-Emitting Diodes."
*Applied Physics Letters* 64(13), 1994, pages 1687–1689.
[doi:10.1063/1.111832](https://doi.org/10.1063/1.111832).

<a id="amb99"></a>**[Amb99]** O. Ambacher and others. "Two-Dimensional Electron Gases Induced by Spontaneous and Piezoelectric Polarization Charges in N- and Ga-Face AlGaN/GaN Heterostructures."
*Journal of Applied Physics* 85(6), 1999, pages 3222–3233.
[doi:10.1063/1.369664](https://doi.org/10.1063/1.369664).

<a id="his00"></a>**[His00]** Digh Hisamoto and others. "FinFET, a Self-Aligned Double-Gate MOSFET Scalable to 20 nm."
*IEEE Transactions on Electron Devices* 47(12), 2000, pages 2320–2325.
[doi:10.1109/16.887014](https://doi.org/10.1109/16.887014).

<a id="cc03"></a>**[CC03]** G. K. Celler and Sorin Cristoloveanu. "Frontiers of Silicon-on-Insulator."
*Journal of Applied Physics* 93(9), 2003, pages 4955–4978.
[doi:10.1063/1.1558223](https://doi.org/10.1063/1.1558223).

<a id="nom04"></a>**[Nom04]** Kenji Nomura and others. "Room-Temperature Fabrication of Transparent Flexible Thin-Film Transistors Using Amorphous Oxide Semiconductors."
*Nature* 432, 2004, pages 488–492.
[doi:10.1038/nature03090](https://doi.org/10.1038/nature03090).

<a id="nov04"></a>**[Nov04]** K. S. Novoselov and others. "Electric Field Effect in Atomically Thin Carbon Films."
*Science* 306, 2004, pages 666–669.
[doi:10.1126/science.1102896](https://doi.org/10.1126/science.1102896).

<a id="lee05"></a>**[Lee05]** Minjoo L. Lee and others. "Strained Si, SiGe, and Ge Channels for High-Mobility Metal-Oxide-Semiconductor Field-Effect Transistors."
*Journal of Applied Physics* 97(1), 2005, article 011101.
[doi:10.1063/1.1819976](https://doi.org/10.1063/1.1819976).

<a id="sd08"></a>**[SD08]** Sayeef Salahuddin and Supriyo Datta. "Use of Negative Capacitance to Provide Voltage Amplification for Low Power Nanoscale Devices."
*Nano Letters* 8(2), 2008, pages 405–410.
[doi:10.1021/nl071804g](https://doi.org/10.1021/nl071804g).

<a id="wb08"></a>**[WB08]** Christopher J. H. Wort and Richard S. Balmer. "Diamond as an Electronic Material."
*Materials Today* 11(1–2), 2008, pages 22–28.
[doi:10.1016/S1369-7021(07)70349-8](https://doi.org/10.1016/S1369-7021(07)70349-8).

<a id="ir11"></a>**[IR11]** Adrian M. Ionescu and Heike Riel. "Tunnel Field-Effect Transistors as Energy-Efficient Electronic Switches."
*Nature* 479, 2011, pages 329–337.
[doi:10.1038/nature10679](https://doi.org/10.1038/nature10679).

<a id="ala11"></a>**[Ala11]** Jesús A. del Alamo. "Nanometre-Scale Electronics with III–V Compound Semiconductors."
*Nature* 479, 2011, pages 317–323.
[doi:10.1038/nature10677](https://doi.org/10.1038/nature10677).

<a id="pil11"></a>**[Pil11]** Ravi Pillarisetty. "Academic and Industry Research Progress in Germanium Nanodevices."
*Nature* 479, 2011, pages 324–328.
[doi:10.1038/nature10678](https://doi.org/10.1038/nature10678).

<a id="rad11"></a>**[Rad11]** B. Radisavljevic and others. "Single-Layer MoS₂ Transistors."
*Nature Nanotechnology* 6, 2011, pages 147–150.
[doi:10.1038/nnano.2010.279](https://doi.org/10.1038/nnano.2010.279).

<a id="bos11"></a>**[Bos11]** T. S. Böscke and others. "Ferroelectricity in Hafnium Oxide Thin Films."
*Applied Physics Letters* 99, 2011, article 102903.
[doi:10.1063/1.3634052](https://doi.org/10.1063/1.3634052).

<a id="hig12"></a>**[Hig12]** Masataka Higashiwaki and others. "Gallium Oxide (Ga₂O₃) Metal-Semiconductor Field-Effect Transistors on Single-Crystal β-Ga₂O₃ (010) Substrates."
*Applied Physics Letters* 100, 2012, article 013504.
[doi:10.1063/1.3674287](https://doi.org/10.1063/1.3674287).

<a id="hol13"></a>**[Hol13]** D. Scott Holmes, Andrew L. Ripple and Marc A. Manheimer. "Energy-Efficient Superconducting Computing: Power Budgets and Requirements."
*IEEE Transactions on Applied Superconductivity* 23(3), 2013.
[doi:10.1109/TASC.2013.2244634](https://doi.org/10.1109/TASC.2013.2244634).

<a id="tak13"></a>**[Tak13]** Naoki Takeuchi, Dan Ozawa, Yuki Yamanashi and Nobuyuki Yoshikawa. "An Adiabatic Quantum Flux Parametron as an Ultra-Low-Power Logic Device."
*Superconductor Science and Technology* 26(3), 2013, article 035010.
[doi:10.1088/0953-2048/26/3/035010](https://doi.org/10.1088/0953-2048/26/3/035010).

<a id="kim15"></a>**[Kim15]** Tsunenobu Kimoto. "Material Science and Device Physics in SiC Technology for High-Voltage Power Devices."
*Japanese Journal of Applied Physics* 54, 2015, article 040103.
[doi:10.7567/JJAP.54.040103](https://doi.org/10.7567/JJAP.54.040103).

<a id="neu16"></a>**[Neu16]** Philip G. Neudeck and others. "Prolonged Silicon Carbide Integrated Circuit Operation in Venus Surface Atmospheric Conditions."
*AIP Advances* 6, 2016, article 125119.
[doi:10.1063/1.4973429](https://doi.org/10.1063/1.4973429).

<a id="lou17"></a>**[Lou17]** N. Loubet and others. "Stacked Nanosheet Gate-All-Around Transistor to Enable Scaling Beyond FinFET."
*Symposium on VLSI Technology*, 2017, pages T230–T231.
[doi:10.23919/VLSIT.2017.7998183](https://doi.org/10.23919/VLSIT.2017.7998183).

<a id="mil17"></a>**[Mil17]** David A. B. Miller. "Attojoule Optoelectronics for Low-Energy Information Processing and Communications."
*Journal of Lightwave Technology* 35(3), 2017, pages 346–396.
[doi:10.1109/JLT.2017.2647779](https://doi.org/10.1109/JLT.2017.2647779).

<a id="she17"></a>**[She17]** Yichen Shen and others. "Deep Learning with Coherent Nanophotonic Circuits."
*Nature Photonics* 11, 2017, pages 441–446.
[doi:10.1038/nphoton.2017.93](https://doi.org/10.1038/nphoton.2017.93).

<a id="tsa18"></a>**[Tsa18]** J. Y. Tsao and others. "Ultrawide-Bandgap Semiconductors: Research Opportunities and Challenges."
*Advanced Electronic Materials* 4(1), 2018, article 1600501.
[doi:10.1002/aelm.201600501](https://doi.org/10.1002/aelm.201600501).

<a id="pea18"></a>**[Pea18]** S. J. Pearton and others. "A Review of Ga₂O₃ Materials, Processing, and Devices."
*Applied Physics Reviews* 5, 2018, article 011301.
[doi:10.1063/1.5006941](https://doi.org/10.1063/1.5006941).

<a id="gan18"></a>**[GaN18]** H. Amano and others. "The 2018 GaN Power Electronics Roadmap."
*Journal of Physics D: Applied Physics* 51, 2018, article 163001.
[doi:10.1088/1361-6463/aaaf9d](https://doi.org/10.1088/1361-6463/aaaf9d).

<a id="man19"></a>**[Man19]** Sasikanth Manipatruni and others. "Scalable Energy-Efficient Magnetoelectric Spin–Orbit Logic."
*Nature* 565, 2019, pages 35–42.
[doi:10.1038/s41586-018-0770-2](https://doi.org/10.1038/s41586-018-0770-2).

<a id="hil19"></a>**[Hil19]** Gage Hills and others. "Modern Microprocessor Built from Complementary Carbon Nanotube Transistors."
*Nature* 572, 2019, pages 595–602.
[doi:10.1038/s41586-019-1493-8](https://doi.org/10.1038/s41586-019-1493-8).

<a id="liu21"></a>**[Liu21]** Yuan Liu and others. "Promises and Prospects of Two-Dimensional Transistors."
*Nature* 591, 2021, pages 43–53.
[doi:10.1038/s41586-021-03339-z](https://doi.org/10.1038/s41586-021-03339-z).

<a id="big21"></a>**[Big21]** John Biggs and others. "A Natively Flexible 32-Bit Arm Microprocessor."
*Nature* 595, 2021, pages 532–536.
[doi:10.1038/s41586-021-03625-w](https://doi.org/10.1038/s41586-021-03625-w).

<a id="zhe21"></a>**[Zhe21]** Zheyang Zheng and others. "Gallium Nitride-Based Complementary Logic Integrated Circuits."
*Nature Electronics* 4, 2021, pages 595–603.
[doi:10.1038/s41928-021-00611-y](https://doi.org/10.1038/s41928-021-00611-y).

<a id="ao25"></a>**[Ao25]** Mingrui Ao and others. "A RISC-V 32-Bit Microprocessor Based on Two-Dimensional Semiconductors."
*Nature* 640, 2025, pages 654–661.
[doi:10.1038/s41586-025-08759-9](https://doi.org/10.1038/s41586-025-08759-9).

<a id="gho25"></a>**[Gho25]** Subir Ghosh and others. "A Complementary Two-Dimensional Material-Based One Instruction Set Computer."
*Nature* 642, 2025, pages 327–335.
[doi:10.1038/s41586-025-08963-7](https://doi.org/10.1038/s41586-025-08963-7).

<a id="yu26"></a>**[Yu26]** Jingjing Yu and others. "Monolithically Integrating Polarization-Doped InGaN p-FET
and GaN n-FET for Complementary Logic Circuits." *Science Advances* 12(32), 2026, article eaec4563.
[doi:10.1126/sciadv.aec4563](https://doi.org/10.1126/sciadv.aec4563).

## Papers on machines and their synthesis

<a id="kun82"></a>**[Kun82]** H. T. Kung. "Why Systolic Architectures?."
*Computer* 15(1), 1982, pages 37–46.
[doi:10.1109/MC.1982.1653825](https://doi.org/10.1109/MC.1982.1653825).

<a id="cd94"></a>**[CD94]** Jason Cong and Yuzheng Ding. "FlowMap: An Optimal Technology Mapping Algorithm for Delay Optimization in Lookup-Table Based FPGA Designs."
*IEEE Transactions on Computer-Aided Design* 13(1), 1994, pages 1–12.
[doi:10.1109/43.273754](https://doi.org/10.1109/43.273754).

<a id="kr07"></a>**[KR07]** Ian Kuon and Jonathan Rose. "Measuring the Gap Between FPGAs and ASICs."
*IEEE Transactions on Computer-Aided Design* 26(2), 2007, pages 203–215.
[doi:10.1109/TCAD.2006.884574](https://doi.org/10.1109/TCAD.2006.884574).

<a id="lin08"></a>**[Lin08]** Erik Lindholm, John Nickolls, Stuart Oberman and John Montrym. "NVIDIA Tesla: A Unified Graphics and Computing Architecture."
*IEEE Micro* 28(2), 2008, pages 39–55.
[doi:10.1109/MM.2008.31](https://doi.org/10.1109/MM.2008.31).

<a id="con11"></a>**[Con11]** Jason Cong and others. "High-Level Synthesis for FPGAs: From Prototyping to Deployment."
*IEEE Transactions on Computer-Aided Design* 30(4), 2011, pages 473–491.
[doi:10.1109/TCAD.2011.2110592](https://doi.org/10.1109/TCAD.2011.2110592).

<a id="esm11"></a>**[Esm11]** Hadi Esmaeilzadeh and others. "Dark Silicon and the End of Multicore Scaling."
*International Symposium on Computer Architecture (ISCA)*, 2011, pages 365–376.
[doi:10.1145/2000064.2000108](https://doi.org/10.1145/2000064.2000108).

<a id="hor14"></a>**[Hor14]** Mark Horowitz. "Computing's Energy Problem (and What We Can Do About It)."
*International Solid-State Circuits Conference (ISSCC)*, 2014, pages 10–14.
[doi:10.1109/ISSCC.2014.6757323](https://doi.org/10.1109/ISSCC.2014.6757323).

<a id="agm16"></a>**[AGM16]** Luca Amarù, Pierre-Emmanuel Gaillardon and Giovanni De Micheli. "Majority-Inverter Graph: A New Paradigm for Logic Optimization."
*IEEE Transactions on Computer-Aided Design* 35(5), 2016, pages 806–819.
[doi:10.1109/TCAD.2015.2488484](https://doi.org/10.1109/TCAD.2015.2488484).

<a id="jou17"></a>**[Jou17]** Norman P. Jouppi and others. "In-Datacenter Performance Analysis of a Tensor Processing Unit."
*International Symposium on Computer Architecture (ISCA)*, 2017, pages 1–12.
[doi:10.1145/3079856.3080246](https://doi.org/10.1145/3079856.3080246).

<a id="che17"></a>**[Che17]** Yu-Hsin Chen, Tushar Krishna, Joel S. Emer and Vivienne Sze. "Eyeriss: An Energy-Efficient Reconfigurable Accelerator for Deep Convolutional Neural Networks."
*IEEE Journal of Solid-State Circuits* 52(1), 2017, pages 127–138.
[doi:10.1109/JSSC.2016.2616357](https://doi.org/10.1109/JSSC.2016.2616357).

<a id="tes19"></a>**[Tes19]** Eleonora Testa, Mathias Soeken, Luca Amarù and Giovanni De Micheli. "Logic Synthesis for Established and Emerging Computing."
*Proceedings of the IEEE* 107(1), 2019, pages 165–184.
[doi:10.1109/JPROC.2018.2869760](https://doi.org/10.1109/JPROC.2018.2869760).

<a id="pp19"></a>**[PP19]** Ghasem Pasandi and Massoud Pedram. "PBMap: A Path Balancing Technology Mapping Algorithm for Single Flux Quantum Logic Circuits."
*IEEE Transactions on Applied Superconductivity* 29(4), 2019.
[doi:10.1109/TASC.2018.2880343](https://doi.org/10.1109/TASC.2018.2880343).

<a id="dal20"></a>**[Dal20]** William J. Dally, Yatish Turakhia and Song Han. "Domain-Specific Hardware Accelerators."
*Communications of the ACM* 63(7), 2020, pages 48–57.
[doi:10.1145/3361682](https://doi.org/10.1145/3361682).

## Lectures and papers on how memory works

<a id="mutd"></a>**[MutD]** Onur Mutlu. "Digital Design and Computer Architecture."
Lectures at ETH Zürich, spring 2025, with slides and videos. Lectures 20 to 22 explain the organization of memory, DRAM and caches.
[Course page](https://safari.ethz.ch/ddca/spring2025/doku.php?id=schedule).

<a id="mutc"></a>**[MutC]** Onur Mutlu. "Computer Architecture."
Lectures at ETH Zürich, autumn 2024, with slides and videos. Lectures 2 to 13: robustness and RowHammer, data retention, latency, memory controllers, and computing in memory.
[Course page](https://safari.ethz.ch/architecture/fall2024/doku.php?id=schedule).

<a id="den68"></a>**[Den68]** Robert H. Dennard. "Field-Effect Transistor Memory."
US patent 3,387,286, filed in 1967, granted in 1968. Reprinted in *IEEE Solid-State Circuits Society Newsletter* 13(1), 2008, pages 17–25.
[doi:10.1109/N-SSC.2008.4785686](https://doi.org/10.1109/N-SSC.2008.4785686).

<a id="see87"></a>**[See87]** Evert Seevinck, Frans J. List and Jan Lohstroh. "Static-Noise Margin Analysis of MOS SRAM Cells."
*IEEE Journal of Solid-State Circuits* 22(5), 1987, pages 748–754.
[doi:10.1109/JSSC.1987.1052809](https://doi.org/10.1109/JSSC.1987.1052809).

<a id="wul95"></a>**[Wul95]** William A. Wulf and Sally A. McKee. "Hitting the Memory Wall: Implications of the Obvious."
*ACM SIGARCH Computer Architecture News* 23(1), 1995, pages 20–24.
[doi:10.1145/216585.216588](https://doi.org/10.1145/216585.216588).

<a id="rix00"></a>**[Rix00]** Scott Rixner and others. "Memory Access Scheduling."
*International Symposium on Computer Architecture (ISCA)*, 2000, pages 128–138.
[doi:10.1145/339647.339668](https://doi.org/10.1145/339647.339668).

<a id="hal09"></a>**[Hal09]** J. Alex Halderman and others. "Lest We Remember: Cold-Boot Attacks on Encryption Keys."
*Communications of the ACM* 52(5), 2009, pages 91–98.
[doi:10.1145/1506409.1506429](https://doi.org/10.1145/1506409.1506429).

<a id="kim12"></a>**[Kim12]** Yoongu Kim and others. "A Case for Exploiting Subarray-Level Parallelism (SALP) in DRAM."
*International Symposium on Computer Architecture (ISCA)*, 2012, pages 368–379.
[doi:10.1109/ISCA.2012.6237032](https://doi.org/10.1109/ISCA.2012.6237032).

<a id="liu12"></a>**[Liu12]** Jamie Liu, Ben Jaiyen, Richard Veras and Onur Mutlu. "RAIDR: Retention-Aware Intelligent DRAM Refresh."
*International Symposium on Computer Architecture (ISCA)*, 2012, pages 1–12.
[doi:10.1109/ISCA.2012.6237001](https://doi.org/10.1109/ISCA.2012.6237001).

<a id="liu13"></a>**[Liu13]** Jamie Liu and others. "An Experimental Study of Data Retention Behavior in Modern DRAM Devices."
*International Symposium on Computer Architecture (ISCA)*, 2013, pages 60–71.
[doi:10.1145/2485922.2485928](https://doi.org/10.1145/2485922.2485928).

<a id="lee13"></a>**[Lee13]** Donghyuk Lee and others. "Tiered-Latency DRAM: A Low Latency and Low Cost DRAM Architecture."
*International Symposium on High Performance Computer Architecture (HPCA)*, 2013, pages 615–626.
[doi:10.1109/HPCA.2013.6522354](https://doi.org/10.1109/HPCA.2013.6522354).

<a id="sea15"></a>**[Sea15]** Mark Seaborn and Thomas Dullien. "Exploiting the DRAM rowhammer bug to gain kernel privileges."
Google Project Zero, March 2015.
[Article](https://projectzero.google/2015/03/exploiting-dram-rowhammer-bug-to-gain.html).

<a id="mut20"></a>**[Mut20]** Onur Mutlu and Jeremie S. Kim. "RowHammer: A Retrospective."
*IEEE Transactions on Computer-Aided Design of Integrated Circuits and Systems* 39(8), 2020, pages 1555–1571.
[doi:10.1109/TCAD.2019.2915318](https://doi.org/10.1109/TCAD.2019.2915318).

<a id="kim20"></a>**[Kim20]** Jeremie S. Kim and others. "Revisiting RowHammer: An Experimental Analysis of Modern DRAM Devices and Mitigation Techniques."
*International Symposium on Computer Architecture (ISCA)*, 2020, pages 638–651.
[doi:10.1109/ISCA45697.2020.00059](https://doi.org/10.1109/ISCA45697.2020.00059).

<a id="fri20"></a>**[Fri20]** Pietro Frigo and others. "TRRespass: Exploiting the Many Sides of Target Row Refresh."
*IEEE Symposium on Security and Privacy*, 2020, pages 747–762.
[doi:10.1109/SP40000.2020.00090](https://doi.org/10.1109/SP40000.2020.00090).

<a id="luo23"></a>**[Luo23]** Haocong Luo and others. "RowPress: Amplifying Read Disturbance in Modern DRAM Chips."
*International Symposium on Computer Architecture (ISCA)*, 2023.
[doi:10.1145/3579371.3589063](https://doi.org/10.1145/3579371.3589063).

<a id="can24"></a>**[Can24]** Oğuzhan Canpolat and others. "Understanding the Security Benefits and Overheads of Emerging Industry Solutions to DRAM Read Disturbance."
Preprint, 2024.
[arXiv:2406.19094](https://arxiv.org/abs/2406.19094).

<a id="luo25"></a>**[Luo25]** Haocong Luo and others. "Revisiting DRAM Read Disturbance: Identifying Inconsistencies Between Experimental Characterization and Device-Level Studies."
Preprint, 2025.
[arXiv:2503.16749](https://arxiv.org/abs/2503.16749).

The photographs in the chapters on memory come from Wikimedia Commons. Each caption names
the author, the source and the license. They keep these licenses.

## Papers on memory and logic in memory

<a id="chu71"></a>**[Chu71]** Leon O. Chua. "Memristor: The Missing Circuit Element."
*IEEE Transactions on Circuit Theory* 18(5), 1971, pages 507–519.
[doi:10.1109/TCT.1971.1083337](https://doi.org/10.1109/TCT.1971.1083337).

<a id="str08"></a>**[Str08]** Dmitri B. Strukov, Gregory S. Snider, Duncan R. Stewart and R. Stanley Williams. "The Missing Memristor Found."
*Nature* 453, 2008, pages 80–83.
[doi:10.1038/nature06932](https://doi.org/10.1038/nature06932).

<a id="bor10"></a>**[Bor10]** Julien Borghetti and others. "'Memristive' Switches Enable 'Stateful' Logic Operations via Material Implication."
*Nature* 464, 2010, pages 873–876.
[doi:10.1038/nature08940](https://doi.org/10.1038/nature08940).

<a id="bur10"></a>**[Bur10]** Geoffrey W. Burr and others. "Phase Change Memory Technology."
*Journal of Vacuum Science & Technology B* 28(2), 2010, pages 223–262.
[doi:10.1116/1.3301579](https://doi.org/10.1116/1.3301579).

<a id="kva14"></a>**[Kva14]** Shahar Kvatinsky and others. "MAGIC: Memristor-Aided Logic."
*IEEE Transactions on Circuits and Systems II* 61(11), 2014, pages 895–899.
[doi:10.1109/TCSII.2014.2357292](https://doi.org/10.1109/TCSII.2014.2357292).

<a id="apa16"></a>**[Apa16]** Dmytro Apalkov, Bernard Dieny and J. M. Slaughter. "Magnetoresistive Random Access Memory."
*Proceedings of the IEEE* 104(10), 2016, pages 1796–1830.
[doi:10.1109/JPROC.2016.2590142](https://doi.org/10.1109/JPROC.2016.2590142).

<a id="jel16"></a>**[Jel16]** Supreet Jeloka, Naveen Bharathwaj Akesh, Dennis Sylvester and David Blaauw. "A 28 nm Configurable Memory (TCAM/BCAM/SRAM) Using Push-Rule 6T Bit Cell Enabling Logic-in-Memory."
*IEEE Journal of Solid-State Circuits* 51(4), 2016, pages 1009–1021.
[doi:10.1109/JSSC.2016.2515510](https://doi.org/10.1109/JSSC.2016.2515510).

<a id="sha16"></a>**[Sha16]** Ali Shafiee and others. "ISAAC: A Convolutional Neural Network Accelerator with In-Situ Analog Arithmetic in Crossbars."
*International Symposium on Computer Architecture (ISCA)*, 2016, pages 14–26.
[doi:10.1109/ISCA.2016.12](https://doi.org/10.1109/ISCA.2016.12).

<a id="gai16"></a>**[Gai16]** Pierre-Emmanuel Gaillardon and others. "The Programmable Logic-in-Memory (PLiM) Computer."
*Design, Automation and Test in Europe (DATE)*, 2016, pages 427–432.
[doi:10.3850/9783981537079_0970](https://doi.org/10.3850/9783981537079_0970).

<a id="soe16"></a>**[Soe16]** Mathias Soeken and others. "An MIG-Based Compiler for Programmable Logic-in-Memory Architectures."
*Design Automation Conference (DAC)*, 2016.
[doi:10.1145/2897937.2897985](https://doi.org/10.1145/2897937.2897985).

<a id="ses17"></a>**[Ses17]** Vivek Seshadri and others. "Ambit: In-Memory Accelerator for Bulk Bitwise Operations Using Commodity DRAM Technology."
*International Symposium on Microarchitecture (MICRO)*, 2017, pages 273–287.
[doi:10.1145/3123939.3124544](https://doi.org/10.1145/3123939.3124544).

<a id="eck18"></a>**[Eck18]** Charles Eckert and others. "Neural Cache: Bit-Serial In-Cache Acceleration of Deep Neural Networks."
*International Symposium on Computer Architecture (ISCA)*, 2018, pages 383–396.
[doi:10.1109/ISCA.2018.00040](https://doi.org/10.1109/ISCA.2018.00040).

<a id="iw18"></a>**[IW18]** Daniele Ielmini and H.-S. Philip Wong. "In-Memory Computing with Resistive Switching Devices."
*Nature Electronics* 1, 2018, pages 333–343.
[doi:10.1038/s41928-018-0092-2](https://doi.org/10.1038/s41928-018-0092-2).

<a id="mut19"></a>**[Mut19]** Onur Mutlu, Saugata Ghose, Juan Gómez-Luna and Rachata Ausavarungnirun. "Processing Data Where It Makes Sense: Enabling In-Memory Computation."
*Microprocessors and Microsystems* 67, 2019, pages 28–41.
[doi:10.1016/j.micpro.2019.01.009](https://doi.org/10.1016/j.micpro.2019.01.009).

<a id="ben20"></a>**[Ben20]** Rotem Ben-Hur and others. "SIMPLER MAGIC: Synthesis and Mapping of In-Memory Logic Executed in a Single Row to Improve Throughput."
*IEEE Transactions on Computer-Aided Design* 39(10), 2020, pages 2434–2447.
[doi:10.1109/TCAD.2019.2931188](https://doi.org/10.1109/TCAD.2019.2931188).

<a id="seb20"></a>**[Seb20]** Abu Sebastian, Manuel Le Gallo, Riduan Khaddam-Aljameh and Evangelos Eleftheriou. "Memory Devices and Applications for In-Memory Computing."
*Nature Nanotechnology* 15, 2020, pages 529–544.
[doi:10.1038/s41565-020-0655-z](https://doi.org/10.1038/s41565-020-0655-z).

<a id="wan22"></a>**[Wan22]** Weier Wan and others. "A Compute-in-Memory Chip Based on Resistive Random-Access Memory."
*Nature* 608, 2022, pages 504–512.
[doi:10.1038/s41586-022-04992-8](https://doi.org/10.1038/s41586-022-04992-8).

## Papers of the SAFARI group on processing in memory

Most are free on arXiv, and the group publishes much of its code at
[github.com/CMU-SAFARI](https://github.com/CMU-SAFARI). [Ambit](#ses17) and
[[Mut19]](#mut19) are in the list above. ComputeDRAM is by another group.

<a id="ses13"></a>**[Ses13]** Vivek Seshadri and others. "RowClone: Fast and Energy-Efficient In-DRAM Bulk Data Copy and Initialization."
*International Symposium on Microarchitecture (MICRO)*, 2013, pages 185–197.
[doi:10.1145/2540708.2540725](https://doi.org/10.1145/2540708.2540725).
A later version is [arXiv:1805.03502](https://arxiv.org/abs/1805.03502).

<a id="kim14"></a>**[Kim14]** Yoongu Kim and others. "Flipping Bits in Memory Without Accessing Them: An Experimental Study of DRAM Disturbance Errors."
*International Symposium on Computer Architecture (ISCA)*, 2014, pages 361–372.
[doi:10.1109/ISCA.2014.6853210](https://doi.org/10.1109/ISCA.2014.6853210).

<a id="ahn15a"></a>**[Ahn15a]** Junwhan Ahn, Sungpack Hong, Sungjoo Yoo, Onur Mutlu and Kiyoung Choi. "A Scalable Processing-in-Memory Accelerator for Parallel Graph Processing."
*International Symposium on Computer Architecture (ISCA)*, 2015, pages 105–117.
[doi:10.1145/2749469.2750386](https://doi.org/10.1145/2749469.2750386).

<a id="ahn15b"></a>**[Ahn15b]** Junwhan Ahn, Sungjoo Yoo, Onur Mutlu and Kiyoung Choi. "PIM-Enabled Instructions: A Low-Overhead, Locality-Aware Processing-in-Memory Architecture."
*International Symposium on Computer Architecture (ISCA)*, 2015, pages 336–348.
[doi:10.1145/2749469.2750385](https://doi.org/10.1145/2749469.2750385).

<a id="bor18"></a>**[Bor18]** Amirali Boroumand and others. "Google Workloads for Consumer Devices: Mitigating Data Movement Bottlenecks."
*Architectural Support for Programming Languages and Operating Systems (ASPLOS)*, 2018, pages 316–331.
[doi:10.1145/3173162.3173177](https://doi.org/10.1145/3173162.3173177).

<a id="gao19"></a>**[Gao19]** Fei Gao, Georgios Tziantzioulis and David Wentzlaff. "ComputeDRAM: In-Memory Compute Using Off-the-Shelf DRAMs."
*International Symposium on Microarchitecture (MICRO)*, 2019, pages 100–113.
[doi:10.1145/3352460.3358260](https://doi.org/10.1145/3352460.3358260).

<a id="ses19"></a>**[Ses19]** Vivek Seshadri and Onur Mutlu. "In-DRAM Bulk Bitwise Execution Engine."
[arXiv:1905.09822](https://arxiv.org/abs/1905.09822), 2019.
Ambit in detail, with the table of addresses.

<a id="haj21"></a>**[Haj21]** Nastaran Hajinazar, Geraldo F. Oliveira and others. "SIMDRAM: A Framework for Bit-Serial SIMD Processing Using DRAM."
*Architectural Support for Programming Languages and Operating Systems (ASPLOS)*, 2021, pages 329–345.
[doi:10.1145/3445814.3446749](https://doi.org/10.1145/3445814.3446749).
The version with appendices is [arXiv:2105.12839](https://arxiv.org/abs/2105.12839).

<a id="olg21"></a>**[Olg21]** Ataberk Olgun and others. "QUAC-TRNG: High-Throughput True Random Number Generation Using Quadruple Row Activation in Commodity DRAM Chips."
*International Symposium on Computer Architecture (ISCA)*, 2021, pages 944–957.
[doi:10.1109/ISCA52012.2021.00078](https://doi.org/10.1109/ISCA52012.2021.00078).

<a id="oli21"></a>**[Oli21]** Geraldo F. Oliveira and others. "DAMOV: A New Methodology and Benchmark Suite for Evaluating Data Movement Bottlenecks."
*IEEE Access* 9, 2021, pages 134457–134502.
[doi:10.1109/ACCESS.2021.3110993](https://doi.org/10.1109/ACCESS.2021.3110993).

<a id="fer22"></a>**[Fer22]** João Dinis Ferreira and others. "pLUTo: Enabling Massively Parallel Computation in DRAM via Lookup Tables."
*International Symposium on Microarchitecture (MICRO)*, 2022, pages 900–919.
[doi:10.1109/MICRO56248.2022.00067](https://doi.org/10.1109/MICRO56248.2022.00067).

<a id="gom22"></a>**[Gom22]** Juan Gómez-Luna and others. "Benchmarking a New Paradigm: Experimental Analysis and Characterization of a Real Processing-in-Memory System."
*IEEE Access* 10, 2022, pages 52565–52608.
[doi:10.1109/ACCESS.2022.3174101](https://doi.org/10.1109/ACCESS.2022.3174101).

<a id="mut22"></a>**[Mut22]** Onur Mutlu, Saugata Ghose, Juan Gómez-Luna and Rachata Ausavarungnirun. "A Modern Primer on Processing in Memory."
In *Emerging Computing: From Devices to Systems*, Springer, 2022, pages 171–243.
[doi:10.1007/978-981-16-7487-7_7](https://doi.org/10.1007/978-981-16-7487-7_7).
Free as [arXiv:2012.03112](https://arxiv.org/abs/2012.03112).

<a id="olg22"></a>**[Olg22]** Ataberk Olgun and others. "PiDRAM: A Holistic End-to-End FPGA-Based Framework for Processing-in-DRAM."
*ACM Transactions on Architecture and Code Optimization* 20(1), 2022, pages 1–31.
[doi:10.1145/3563697](https://doi.org/10.1145/3563697).

<a id="par22"></a>**[Par22]** Jisung Park and others. "Flash-Cosmos: In-Flash Bulk Bitwise Operations Using Inherent Computation Capability of NAND Flash Memory."
*International Symposium on Microarchitecture (MICRO)*, 2022, pages 937–955.
[doi:10.1109/MICRO56248.2022.00069](https://doi.org/10.1109/MICRO56248.2022.00069).

<a id="olg23"></a>**[Olg23]** Ataberk Olgun and others. "DRAM Bender: An Extensible and Versatile FPGA-Based Infrastructure to Easily Test State-of-the-Art DRAM Chips."
*IEEE Transactions on Computer-Aided Design* 42(12), 2023, pages 5098–5112.
[doi:10.1109/TCAD.2023.3282172](https://doi.org/10.1109/TCAD.2023.3282172).

<a id="oli23"></a>**[Oli23]** Geraldo F. Oliveira and others. "DaPPA: A Unified Data-Parallel Programming Framework for Efficient Processing-in-Memory Execution."
[arXiv:2310.10168](https://arxiv.org/abs/2310.10168), 2023, revised 2026.

<a id="mut24"></a>**[Mut24]** Onur Mutlu, Ataberk Olgun, Geraldo F. Oliveira and İsmail Emir Yüksel. "Memory-Centric Computing: Recent Advances in Processing-in-DRAM."
*International Electron Devices Meeting (IEDM)*, 2024.
[doi:10.1109/IEDM50854.2024.10873410](https://doi.org/10.1109/IEDM50854.2024.10873410).

<a id="oli24"></a>**[Oli24]** Geraldo F. Oliveira and others. "MIMDRAM: An End-to-End Processing-Using-DRAM System for High-Throughput, Energy-Efficient and Programmer-Transparent Multiple-Instruction Multiple-Data Computing."
*High-Performance Computer Architecture (HPCA)*, 2024, pages 186–203.
[doi:10.1109/HPCA57654.2024.00024](https://doi.org/10.1109/HPCA57654.2024.00024).

<a id="yuk24a"></a>**[Yuk24a]** İsmail Emir Yüksel and others. "Functionally-Complete Boolean Logic in Real DRAM Chips: Experimental Characterization and Analysis."
*High-Performance Computer Architecture (HPCA)*, 2024, pages 280–296.
[doi:10.1109/HPCA57654.2024.00030](https://doi.org/10.1109/HPCA57654.2024.00030).

<a id="yuk24b"></a>**[Yuk24b]** İsmail Emir Yüksel and others. "Simultaneous Many-Row Activation in Off-the-Shelf DRAM Chips: Experimental Characterization and Analysis."
*Dependable Systems and Networks (DSN)*, 2024, pages 99–114.
[doi:10.1109/DSN58291.2024.00024](https://doi.org/10.1109/DSN58291.2024.00024).

<a id="oli25"></a>**[Oli25]** Geraldo F. Oliveira and others. "Proteus: Achieving High-Performance Processing-Using-DRAM with Dynamic Bit-Precision, Adaptive Data Representation, and Flexible Arithmetic."
*International Conference on Supercomputing (ICS)*, 2025, pages 473–494.
[doi:10.1145/3721145.3730420](https://doi.org/10.1145/3721145.3730420).

<a id="yuk25"></a>**[Yuk25]** İsmail Emir Yüksel and others. "PuDHammer: Experimental Analysis of Read Disturbance Effects of Processing-using-DRAM in Real DRAM Chips."
*International Symposium on Computer Architecture (ISCA)*, 2025, pages 757–775.
[doi:10.1145/3695053.3731030](https://doi.org/10.1145/3695053.3731030).

<a id="sgo26"></a>**[Sgo26]** Konstantinos Sgouras and others. "PolyPUM: High Performance Processing-Using-DRAM via Dynamic Number Representation Selection."
[arXiv:2612.12989](https://arxiv.org/abs/2612.12989), 2026.

## Standards, formats and projects

<a id="sv"></a>**[SV]** *IEEE Std 1800-2023: SystemVerilog, Unified Hardware Design,
Specification, and Verification Language.*
[IEEE](https://standards.ieee.org/standard/1800-2023.html). The importer's subset is
defined against the previous edition, 1800-2017.

<a id="rv"></a>**[RV]** *The RISC-V Instruction Set Manual, Volume I: Unprivileged
Architecture.* [RV32I chapter](https://docs.riscv.org/reference/isa/unpriv/rv32.html).

<a id="aiger"></a>**[AIGER]** Armin Biere, Keijo Heljanko and Siert Wieringa. *AIGER 1.9 and
Beyond.* Technical Report 11/2, Johannes Kepler University Linz, 2011.
[Project page](https://fmv.jku.at/aiger).

<a id="sky"></a>**[SKY]** *SkyWater SKY130 process design kit.*
[Documentation](https://skywater-pdk.readthedocs.io/en/main/contents/libraries/foundry-provided.html).

<a id="circt"></a>**[CIRCT]** *Circuit IR Compilers and Tools.*
[circt.llvm.org](https://circt.llvm.org).

<a id="pli"></a>**[Pli]** *pliron, an extensible compiler framework in Rust.*
[Repository](https://github.com/pliron-org/pliron).

<a id="iof"></a>**[Iof]** Ioffe Institute. *New Semiconductor Materials: Characteristics and Properties.*
[Tables online](https://www.ioffe.ru/SVA/NSM/Semicond/). Measured data for Si, Ge, GaAs, GaN,
SiC, InP and others, each with its source.

<a id="usgs"></a>**[USGS]** U.S. Geological Survey. *Mineral Commodity Summaries 2026: Gallium.*
[Data sheet](https://pubs.usgs.gov/periodicals/mcs2026/mcs2026-gallium.pdf).
