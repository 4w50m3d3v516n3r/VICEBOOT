# vbui.mk - builds libvbui.a: the VICEBOOT settings UI engine plus VICE's own
# SDL menu definitions, copied unchanged into this directory by xtask
# (ADR 0019). Run from src/arch/headless:
#   make -f vbui/vbui.mk VBCOMPILE="<the headless library's $(COMPILE)>" vbui/libvbui.a
# This file is part of VICEBOOT's port of VICE (GPL-2.0-or-later).

VBTOP := ../../..
VBUI := vbui
# What VICE's SDL Makefile adds to the headless include path.
VBUI_INC := -I$(VBUI) \
	-I$(VBTOP)/src/arch/shared/hotkeys \
	-I$(VBTOP)/src/gfxoutputdrv \
	-I$(VBTOP)/src/lib \
	-I$(VBTOP)/src/platform \
	-I$(VBTOP)/src/plus4/cart \
	-I$(VBTOP)/src/printerdrv \
	-I$(VBTOP)/src/userport \
	-I$(VBTOP)/src/vdrive \
	-I$(VBTOP)/src/video
AR ?= ar
RANLIB ?= ranlib

VBUI_SRC := $(wildcard $(VBUI)/*.c)
VBUI_OBJ := $(VBUI_SRC:.c=.o)

$(VBUI)/libvbui.a: $(VBUI_OBJ)
	rm -f $@
	$(AR) cr $@ $^
	$(RANLIB) $@

$(VBUI)/%.o: $(VBUI)/%.c $(VBUI)/vbui.mk
	$(VBCOMPILE) $(VBUI_INC) -include vice.h -include $(VBUI)/vbui_shim.h -MMD -MP -c -o $@ $<

-include $(VBUI_OBJ:.o=.d)
