<script setup>
import { ref, computed, onMounted, onUnmounted, nextTick } from 'vue';

const props = defineProps({
  modelValue: {
    type: String,
    default: ''
  },
  // Soporta ítems planos { label, value, isPlaceholder? } o grupos { group: string, options: [...] }
  items: {
    type: Array,
    default: () => []
  },
  placeholder: {
    type: String,
    default: 'Seleccionar...'
  },
  id: {
    type: String,
    default: ''
  }
});

const emit = defineEmits(['update:modelValue', 'change']);

const isOpen = ref(false);
const openUpward = ref(false);
const rootRef = ref(null);
const triggerRef = ref(null);

const flatOptions = computed(() => {
  const result = [];
  for (const item of props.items) {
    if (item && Array.isArray(item.options)) {
      result.push(...item.options);
    } else if (item) {
      result.push(item);
    }
  }
  return result;
});

const selectedOption = computed(() => {
  return flatOptions.value.find(o => o.value === props.modelValue) || null;
});

const displayLabel = computed(() => {
  if (selectedOption.value) return selectedOption.value.label;
  return props.placeholder;
});

const isPlaceholderActive = computed(() => {
  return !props.modelValue || Boolean(selectedOption.value?.isPlaceholder);
});

const computeDirection = () => {
  if (!triggerRef.value) {
    openUpward.value = false;
    return;
  }
  const triggerRect = triggerRef.value.getBoundingClientRect();
  const scrollParent = triggerRef.value.closest('.modal-body-scroll');
  const containerBottom = scrollParent
    ? scrollParent.getBoundingClientRect().bottom
    : window.innerHeight;
  const containerTop = scrollParent
    ? scrollParent.getBoundingClientRect().top
    : 0;

  const spaceBelow = containerBottom - triggerRect.bottom;
  const spaceAbove = triggerRect.top - containerTop;
  const estimatedMenuHeight = 250;

  openUpward.value = spaceBelow < estimatedMenuHeight && spaceAbove > spaceBelow;
};

const toggle = () => {
  if (isOpen.value) {
    isOpen.value = false;
    return;
  }
  computeDirection();
  isOpen.value = true;
  nextTick(() => computeDirection());
};

const selectOption = (opt) => {
  isOpen.value = false;
  if (opt.value !== props.modelValue) {
    emit('update:modelValue', opt.value);
    emit('change', opt.value);
  }
};

const handleClickOutside = (e) => {
  if (!isOpen.value) return;
  if (rootRef.value && !rootRef.value.contains(e.target)) {
    isOpen.value = false;
  }
};

const handleKeydown = (e) => {
  if (e.key === 'Escape' && isOpen.value) {
    e.stopPropagation();
    isOpen.value = false;
  }
};

onMounted(() => {
  document.addEventListener('pointerdown', handleClickOutside, true);
  document.addEventListener('keydown', handleKeydown, true);
});

onUnmounted(() => {
  document.removeEventListener('pointerdown', handleClickOutside, true);
  document.removeEventListener('keydown', handleKeydown, true);
});
</script>

<template>
  <div
    ref="rootRef"
    class="zenit-dropdown"
    :class="{ 'is-open': isOpen, 'open-upward': openUpward }"
  >
    <button
      :id="id || undefined"
      ref="triggerRef"
      type="button"
      class="zenit-dropdown-trigger"
      :class="{ 'is-placeholder': isPlaceholderActive }"
      :aria-expanded="isOpen"
      aria-haspopup="listbox"
      @click.stop="toggle"
    >
      <span class="zenit-dropdown-label">{{ displayLabel }}</span>
      <span class="zenit-dropdown-arrow" aria-hidden="true"></span>
    </button>

    <div v-if="isOpen" class="zenit-dropdown-menu" role="listbox">
      <template v-for="(item, idx) in items" :key="idx">
        <!-- Grupo con etiqueta -->
        <template v-if="item && Array.isArray(item.options)">
          <div v-if="item.options.length > 0" class="zenit-dropdown-group">
            <div class="zenit-dropdown-group-label">{{ item.group }}</div>
            <button
              v-for="opt in item.options"
              :key="opt.value"
              type="button"
              role="option"
              class="zenit-dropdown-option"
              :class="{
                'is-selected': opt.value === modelValue,
                'is-placeholder-opt': opt.isPlaceholder
              }"
              :aria-selected="opt.value === modelValue"
              @click.stop="selectOption(opt)"
            >
              <span class="zenit-option-text">{{ opt.label }}</span>
              <span v-if="opt.value === modelValue" class="zenit-option-check">✓</span>
            </button>
          </div>
        </template>

        <!-- Opción directa (sin grupo) -->
        <button
          v-else-if="item"
          type="button"
          role="option"
          class="zenit-dropdown-option"
          :class="{
            'is-selected': item.value === modelValue,
            'is-placeholder-opt': item.isPlaceholder
          }"
          :aria-selected="item.value === modelValue"
          @click.stop="selectOption(item)"
        >
          <span class="zenit-option-text">{{ item.label }}</span>
          <span v-if="item.value === modelValue" class="zenit-option-check">✓</span>
        </button>
      </template>
    </div>
  </div>
</template>

<style scoped>
.zenit-dropdown {
  position: relative;
  width: 100%;
  flex: 1;
}

.zenit-dropdown.is-open {
  z-index: 3000;
}

.zenit-dropdown-trigger {
  width: 100%;
  height: 38px;
  padding: 0 38px 0 12px;
  background-color: #202024;
  border: 1px solid #303034;
  border-radius: 10px;
  color: var(--white, #F0F0F0);
  font-size: 0.85rem;
  font-family: inherit;
  cursor: pointer;
  outline: none;
  display: flex;
  align-items: center;
  justify-content: space-between;
  text-align: left;
  position: relative;
  transition: border-color 0.15s ease, background-color 0.15s ease;
  box-sizing: border-box;
}

.zenit-dropdown-trigger:hover,
.zenit-dropdown.is-open .zenit-dropdown-trigger {
  border-color: var(--primary, #00f2aa);
  background-color: #2a2a2e;
}

.zenit-dropdown-trigger.is-placeholder {
  color: rgba(255, 255, 255, 0.45);
}

.zenit-dropdown-label {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  flex: 1;
}

.zenit-dropdown-arrow {
  position: absolute;
  right: 15px;
  top: 50%;
  width: 8px;
  height: 8px;
  border-right: 2px solid var(--white, #F0F0F0);
  border-bottom: 2px solid var(--white, #F0F0F0);
  transform: translateY(-70%) rotate(45deg);
  transition: transform 0.15s ease;
  pointer-events: none;
  opacity: 0.85;
}

.zenit-dropdown.is-open .zenit-dropdown-arrow {
  transform: translateY(-30%) rotate(-135deg);
}

.zenit-dropdown-menu {
  position: absolute;
  left: 0;
  right: 0;
  top: calc(100% + 6px);
  z-index: 3001;
  background: #18181e;
  border: 1px solid rgba(255, 255, 255, 0.16);
  border-radius: 12px;
  padding: 6px;
  max-height: 245px;
  overflow-y: auto;
  overflow-x: hidden;
  box-shadow: 0 12px 28px rgba(0, 0, 0, 0.72);
  scrollbar-width: thin;
  scrollbar-color: rgba(255, 255, 255, 0.25) transparent;
}

.zenit-dropdown.open-upward .zenit-dropdown-menu {
  top: auto;
  bottom: calc(100% + 6px);
}

.zenit-dropdown-menu::-webkit-scrollbar {
  width: 6px;
  display: block;
}

.zenit-dropdown-menu::-webkit-scrollbar-track {
  background: transparent;
}

.zenit-dropdown-menu::-webkit-scrollbar-thumb {
  background: rgba(255, 255, 255, 0.22);
  border-radius: 6px;
}

.zenit-dropdown-group + .zenit-dropdown-group {
  margin-top: 6px;
  padding-top: 6px;
  border-top: 1px solid rgba(255, 255, 255, 0.08);
}

.zenit-dropdown-group-label {
  padding: 6px 10px 4px;
  font-size: 0.72rem;
  font-weight: 700;
  text-transform: uppercase;
  letter-spacing: 0.6px;
  color: var(--primary, #00f2aa);
  user-select: none;
}

.zenit-dropdown-option {
  width: 100%;
  background: transparent;
  border: none;
  border-radius: 8px;
  padding: 8px 10px;
  color: var(--white, #F0F0F0);
  font-size: 0.85rem;
  font-family: inherit;
  text-align: left;
  cursor: pointer;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  transition: background-color 0.12s ease, color 0.12s ease;
}

.zenit-dropdown-option:hover {
  background: rgba(255, 255, 255, 0.09);
}

.zenit-dropdown-option.is-selected {
  background: rgba(var(--primary-rgb, 0, 242, 170), 0.16);
  color: var(--primary, #00f2aa);
  font-weight: 600;
}

.zenit-dropdown-option.is-placeholder-opt {
  color: rgba(255, 255, 255, 0.5);
}

.zenit-option-text {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  flex: 1;
}

.zenit-option-check {
  flex-shrink: 0;
  font-size: 0.85rem;
  font-weight: 800;
}
</style>
