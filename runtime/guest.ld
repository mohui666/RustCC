ENTRY(_start)
PHDRS {
    text PT_LOAD FLAGS(5);
    rodata PT_LOAD FLAGS(4);
    data PT_LOAD FLAGS(6);
}
SECTIONS {
    . = 0x40000000;
    .text : { *(.text .text.*) } :text
    .rodata : ALIGN(4096) { *(.rodata .rodata.* .srodata*) } :rodata
    .data : ALIGN(4096) { *(.data .data.* .got .got.*) } :data
    .bss (NOLOAD) : { *(.bss .bss.* COMMON) } :data
    /* 2 MiB user region, 192 KiB stack, one unmapped guard page. */
    ASSERT(. <= 0x401cf000, "program exceeds RustLinux user memory")
    /DISCARD/ : { *(.comment .eh_frame* .note*) }
}
