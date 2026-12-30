/* The bootloader. The chip's ROM loads this from flash offset 0. */
MEMORY
{
  iram : org = 0x40100000, len = 0x8000
  dram : org = 0x3FFE8000, len = 0x14000
}

ENTRY(call_user_start)

SECTIONS
{
  /* Copied to the top of IRAM before it loads the application over this
     bootloader. Literals first: the code reaches them relative to itself. */
  .stage2 : ALIGN(4)
  {
    _stage2_start = .;
    *(.stage2.literal .stage2.text.literal .literal.stage2 .literal.stage2.*)
    _stage2_literals_end = .;
    *(.stage2.text .stage2.text.*)
    . = ALIGN(4);
    _stage2_end = .;
  } >iram

  .text : ALIGN(4) { *(.literal .text .literal.* .text.*) } >iram
  .rodata : ALIGN(4) { *(.rodata .rodata.*) } >dram
  .data : ALIGN(4) { *(.data .data.*) } >dram
  .bss (NOLOAD) : ALIGN(4) { *(.bss .bss.* COMMON) } >dram
}

ASSERT(SIZEOF(.bss) == 0, "the ROM does not clear .bss")
ASSERT(_stage2_end - _stage2_start <= 0x400, "stage2 is larger than 1 KB")

INCLUDE "eagle.rom.addr.v6.ld"
