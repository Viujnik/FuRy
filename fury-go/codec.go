// Package fury binds normal Go structs to the Rust FuRy codec.
package fury

/*
#cgo !postgres LDFLAGS: -lfury_ffi
#cgo CFLAGS: -I${SRCDIR}/include
#include <fury/abi.h>
*/
import "C"

import (
	"encoding/binary"
	"fmt"
	"math"
	"reflect"
	"runtime"
	"strings"
	"sync"
	"unicode"
	"unsafe"
)

const maxCells = 100_000
const maxBytes = 16 << 20

// Date is a civil date represented as days since 1970-01-01.
type Date int32

// Timestamp is a timezone-free timestamp in microseconds since 1970-01-01.
type Timestamp int64

// UUID contains the canonical 16 bytes in their usual textual order.
type UUID [16]byte

type field struct {
	name     string
	index    int
	kind     C.uint32_t
	optional bool
}

// Model compiles the schema for T once. Methods may share it concurrently.
// Close it after use and pass it by pointer.
type Model[T any] struct {
	mu     sync.RWMutex
	schema *C.FurySchema
	fields []field
}

// New binds exported struct fields. By default, their names use snake_case.
// Set a fury tag to use a different name or to omit the field with "-".
func New[T any]() (*Model[T], error) {
	model := reflect.TypeFor[T]()
	if model.Kind() != reflect.Struct || model.Name() == "" {
		return nil, fmt.Errorf("FuRy expects a named struct, got %v", model)
	}
	if err := requireABI(); err != nil {
		return nil, err
	}
	info := &Model[T]{}
	var descriptors []C.FuryField
	var pins runtime.Pinner
	defer pins.Unpin()
	for i := range model.NumField() {
		f := model.Field(i)
		name := f.Tag.Get("fury")
		if !f.IsExported() || name == "-" {
			continue
		}
		if name == "" {
			name = snakeCase(f.Name)
		}
		base, nullable := f.Type, f.Type.Kind() == reflect.Ptr
		if nullable {
			base = base.Elem()
		}
		kind := scalarKind(base)
		if kind == 0 {
			return nil, fmt.Errorf("unsupported FuRy field %s of type %v", f.Name, f.Type)
		}
		descriptor := C.FuryField{name: textSlice(&pins, name), kind: kind}
		if nullable {
			descriptor.nullable = 1
		}
		info.fields = append(info.fields, field{name, i, kind, nullable})
		descriptors = append(descriptors, descriptor)
	}
	status := C.fury_schema_new(textSlice(&pins, model.Name()), unsafe.SliceData(descriptors),
		C.size_t(len(descriptors)), &info.schema)
	if err := check("schema", status); err != nil {
		return nil, err
	}
	return info, nil
}

func (m *Model[T]) Close() {
	m.mu.Lock()
	defer m.mu.Unlock()
	C.fury_schema_free(m.schema)
	m.schema = nil
}

func (m *Model[T]) Encode(row T) ([]byte, error) {
	return m.EncodePage([]T{row})
}

func (m *Model[T]) Decode(data []byte) (T, error) {
	var zero T
	rows, err := m.DecodePage(data, 1)
	if err != nil {
		return zero, err
	}
	if len(rows) != 1 {
		return zero, fmt.Errorf("FuRy record is empty")
	}
	return rows[0], nil
}

func (m *Model[T]) EncodePage(rows []T) ([]byte, error) {
	m.mu.RLock()
	defer m.mu.RUnlock()
	if m.schema == nil {
		return nil, fmt.Errorf("FuRy model is closed")
	}
	if len(rows) > maxCells/len(m.fields) {
		return nil, fmt.Errorf("FuRy page exceeds the cell limit")
	}
	var pins runtime.Pinner
	defer pins.Unpin()
	cells := make([]C.FuryCell, len(rows)*len(m.fields))
	remaining := maxBytes
	for i := range rows {
		value := reflect.ValueOf(&rows[i]).Elem()
		for j, field := range m.fields {
			cell, err := encodeCell(&pins, field.kind, value.Field(field.index), &remaining)
			if err != nil {
				return nil, fmt.Errorf("FuRy field %q: %w", field.name, err)
			}
			cells[i*len(m.fields)+j] = cell
		}
	}
	var buffer C.FuryBuffer
	status := C.fury_encode_page(m.schema, unsafe.SliceData(cells), C.size_t(len(cells)),
		C.size_t(len(rows)), &buffer)
	if err := check("encode", status); err != nil {
		return nil, err
	}
	defer C.fury_buffer_free(buffer)
	return C.GoBytes(unsafe.Pointer(buffer.data), C.int(buffer.len)), nil
}

func (m *Model[T]) DecodePage(data []byte, maxRows int) ([]T, error) {
	m.mu.RLock()
	defer m.mu.RUnlock()
	if m.schema == nil || maxRows < 0 || maxRows > maxCells {
		return nil, fmt.Errorf("closed FuRy model or invalid row limit")
	}
	bytes := C.FurySlice{data: (*C.uint8_t)(unsafe.Pointer(unsafe.SliceData(data))), len: C.size_t(len(data))}
	var page *C.FuryPage
	status := C.fury_decode_page(m.schema, bytes, C.size_t(maxRows), &page)
	runtime.KeepAlive(data)
	if err := check("decode", status); err != nil {
		return nil, err
	}
	return m.materializePage(page)
}

// materializePage consumes the Rust handle using the immutable field metadata.
// Strings and bytes are copied into Go values before the Rust page is freed.
func (m *Model[T]) materializePage(page *C.FuryPage) ([]T, error) {
	defer C.fury_page_free(page)
	var view C.FuryPageView
	if err := check("view", C.fury_page_view(page, &view)); err != nil {
		return nil, err
	}
	result := make([]T, int(view.rows))
	cells := unsafe.Slice(view.cells, len(result)*len(m.fields))
	input := unsafe.Slice(view.input.data, int(view.input.len))
	for i := range result {
		row := reflect.ValueOf(&result[i]).Elem()
		for j, field := range m.fields {
			cell := cells[i*len(m.fields)+j]
			value := row.Field(field.index)
			if cell.state != C.FURY_PRESENT {
				if !field.optional {
					return nil, fmt.Errorf("FuRy row %d lacks required field %q", i, field.name)
				}
				continue
			}
			if field.optional {
				value.Set(reflect.New(value.Type().Elem()))
				value = value.Elem()
			}
			if err := decodeCell(value, field.kind, cell, input); err != nil {
				return nil, fmt.Errorf("FuRy field %q: %w", field.name, err)
			}
		}
	}
	return result, nil
}

func encodeCell(pins *runtime.Pinner, kind C.uint32_t, value reflect.Value, budget *int) (C.FuryCell, error) {
	cell := C.FuryCell{state: C.FURY_PRESENT}
	if value.Kind() == reflect.Ptr {
		if value.IsNil() {
			cell.state = C.FURY_NULL
			return cell, nil
		}
		value = value.Elem()
	}
	if kind == C.FURY_UUID {
		bytes := value.Interface().(UUID)
		cell.bits = [2]C.uint64_t{C.uint64_t(binary.LittleEndian.Uint64(bytes[:8])),
			C.uint64_t(binary.LittleEndian.Uint64(bytes[8:]))}
		return cell, nil
	}
	var bits uint64
	switch value.Kind() {
	case reflect.String:
		text := value.String()
		if len(text) > *budget {
			return cell, fmt.Errorf("byte budget exceeded")
		}
		*budget -= len(text)
		cell.bytes = textSlice(pins, text)
	case reflect.Slice:
		bytes := value.Bytes()
		if len(bytes) > *budget {
			return cell, fmt.Errorf("byte budget exceeded")
		}
		*budget -= len(bytes)
		cell.bytes = pinnedSlice(pins, unsafe.SliceData(bytes), len(bytes))
	case reflect.Bool:
		if value.Bool() {
			bits = 1
		}
	case reflect.Float32:
		bits = uint64(math.Float32bits(float32(value.Float())))
	case reflect.Float64:
		bits = math.Float64bits(value.Float())
	case reflect.Int, reflect.Int8, reflect.Int16, reflect.Int32, reflect.Int64:
		bits = uint64(value.Int())
	default:
		bits = value.Uint()
	}
	cell.bits[0] = C.uint64_t(bits)
	return cell, nil
}

func decodeCell(value reflect.Value, kind C.uint32_t, cell C.FuryDecodedCell, input []C.uint8_t) error {
	bits := uint64(cell.bits[0])
	switch value.Kind() {
	case reflect.String, reflect.Slice:
		start, length := int(cell.offset), int(cell.len)
		if start < 0 || start > len(input) || length < 0 || length > len(input)-start {
			return fmt.Errorf("invalid decoded slice bounds")
		}
		part := unsafe.Slice((*byte)(unsafe.Pointer(unsafe.SliceData(input[start:start+length]))), length)
		if kind == C.FURY_STRING {
			value.SetString(string(part))
		} else {
			value.SetBytes(append([]byte{}, part...))
		}
	case reflect.Bool:
		value.SetBool(bits != 0)
	case reflect.Float32:
		value.SetFloat(float64(math.Float32frombits(uint32(bits))))
	case reflect.Float64:
		value.SetFloat(math.Float64frombits(bits))
	case reflect.Int, reflect.Int8, reflect.Int16, reflect.Int32, reflect.Int64:
		if value.OverflowInt(int64(bits)) {
			return fmt.Errorf("signed overflow")
		}
		value.SetInt(int64(bits))
	case reflect.Array:
		var uuid UUID
		binary.LittleEndian.PutUint64(uuid[:8], bits)
		binary.LittleEndian.PutUint64(uuid[8:], uint64(cell.bits[1]))
		value.Set(reflect.ValueOf(uuid))
	default:
		if value.OverflowUint(bits) {
			return fmt.Errorf("unsigned overflow")
		}
		value.SetUint(bits)
	}
	return nil
}

func scalarKind(typ reflect.Type) C.uint32_t {
	switch typ {
	case reflect.TypeFor[Date]():
		return C.FURY_DATE
	case reflect.TypeFor[Timestamp]():
		return C.FURY_TIMESTAMP
	case reflect.TypeFor[UUID]():
		return C.FURY_UUID
	}
	if typ.Kind() == reflect.Slice && typ.Elem() == reflect.TypeFor[byte]() {
		return C.FURY_BYTES
	}
	return kinds[typ.Kind()]
}

var kinds = map[reflect.Kind]C.uint32_t{
	reflect.Int: C.FURY_I64, reflect.Int8: C.FURY_I8, reflect.Int16: C.FURY_I16,
	reflect.Int32: C.FURY_I32, reflect.Int64: C.FURY_I64,
	reflect.Uint: C.FURY_U64, reflect.Uint8: C.FURY_U8, reflect.Uint16: C.FURY_U16,
	reflect.Uint32: C.FURY_U32, reflect.Uint64: C.FURY_U64,
	reflect.Float32: C.FURY_F32, reflect.Float64: C.FURY_F64,
	reflect.String: C.FURY_STRING, reflect.Bool: C.FURY_BOOL,
}

func snakeCase(name string) string {
	var result strings.Builder
	letters := []rune(name)
	for i, r := range letters {
		if i > 0 && unicode.IsUpper(r) && (unicode.IsLower(letters[i-1]) ||
			(unicode.IsUpper(letters[i-1]) && i+1 < len(letters) && unicode.IsLower(letters[i+1]))) {
			result.WriteByte('_')
		}
		result.WriteRune(unicode.ToLower(r))
	}
	return result.String()
}

func textSlice(pins *runtime.Pinner, text string) C.FurySlice {
	return pinnedSlice(pins, unsafe.StringData(text), len(text))
}

func pinnedSlice(pins *runtime.Pinner, data *byte, length int) C.FurySlice {
	if length == 0 {
		return C.FurySlice{}
	}
	pins.Pin(data)
	return C.FurySlice{data: (*C.uint8_t)(unsafe.Pointer(data)), len: C.size_t(length)}
}

func requireABI() error {
	if C.fury_abi_version() != 1 {
		return fmt.Errorf("FuRy ABI version 1 is required")
	}
	return nil
}

// StatusError reports an operation rejected by the native FuRy library.
type StatusError struct {
	Operation string
	Code      uint32
}

func (err *StatusError) Error() string {
	return fmt.Sprintf("FuRy %s failed with status %d", err.Operation, err.Code)
}

func check(operation string, status C.FuryStatus) error {
	if status != C.FURY_OK {
		return &StatusError{Operation: operation, Code: uint32(status)}
	}
	return nil
}
