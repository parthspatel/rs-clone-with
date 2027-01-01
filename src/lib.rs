//! `#[derive(CloneWith)]` generates methods that return a copy of a struct with
//! some fields changed, leaving the original untouched.
//!
//! Two styles are generated:
//!
//! * `value.with_field(x)` changes one field. It calls `Clone::clone` on the
//!   whole struct, so it needs `Self: Clone`.
//! * `value.with().field_a(x).field_b(y).build()` changes any number of fields
//!   in one pass. Fields you replace are never cloned; every other field is
//!   cloned exactly once. It needs every field type to be `Clone`.
//!
//! See [`CloneWith`] for details and options.

use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote, quote_spanned};
use syn::spanned::Spanned;
use syn::ext::IdentExt;
use syn::punctuated::Punctuated;
use syn::{
    parse_macro_input, parse_quote, Data, DeriveInput, Field, Fields, GenericParam, Ident, Token,
    Visibility,
};

/// Derives `with_*` methods and a lazy patch builder for a struct with named fields.
///
/// # Changing one field
///
/// `with_<field>(&self, value)` clones the struct and replaces one field. The
/// struct must implement `Clone`.
///
/// ```rust
/// use clone_with::CloneWith;
///
/// #[derive(Clone, CloneWith)]
/// struct MyStruct {
///     my_field: u32,
/// }
///
/// let original = MyStruct { my_field: 1 };
/// let modified = original.with_my_field(2);
///
/// assert_eq!(original.my_field, 1);
/// assert_eq!(modified.my_field, 2);
/// ```
///
/// # Changing several fields
///
/// Chaining `with_*` calls clones the whole struct once per call. `with()`
/// returns a `<Name>Patch` that records the new values and builds the result in
/// one pass: replaced fields are not cloned at all, the rest are cloned once.
///
/// ```rust
/// use clone_with::CloneWith;
///
/// #[derive(Clone, CloneWith)]
/// struct User {
///     id: u32,
///     name: String,
///     bio: String,
/// }
///
/// let original = User { id: 0, name: String::new(), bio: "hello".to_string() };
/// let updated = original.with().id(42).name("John".to_string()).build();
///
/// assert_eq!(original.id, 0);
/// assert_eq!(updated.id, 42);
/// assert_eq!(updated.name, "John");
/// assert_eq!(updated.bio, "hello");
/// ```
///
/// The patch clones field by field, so it does **not** call a hand-written
/// `Clone` impl on the struct, and it requires every field type to be `Clone`.
///
/// # Visibility
///
/// Each setter has the same visibility as its field, so a private field cannot
/// be changed from outside its module.
///
/// # Options
///
/// `#[clone_with(no_patch)]` on the struct turns the patch builder off, leaving
/// only the `with_*` methods. Use it when a field is not `Clone` (and the struct
/// has a hand-written `Clone`), or when `with`, `build` or `<Name>Patch` would
/// clash with your own items.
#[proc_macro_derive(CloneWith, attributes(clone_with))]
pub fn clone_with_derive(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    expand(&input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// Struct-level settings read from `#[clone_with(...)]`.
struct Options {
    patch: bool,
}

fn parse_options(input: &DeriveInput) -> syn::Result<Options> {
    let mut options = Options { patch: true };
    for attr in &input.attrs {
        if !attr.path().is_ident("clone_with") {
            continue;
        }
        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("no_patch") {
                options.patch = false;
                Ok(())
            } else {
                Err(meta.error("unknown `clone_with` option; expected `no_patch`"))
            }
        })?;
    }
    Ok(options)
}

fn named_fields(input: &DeriveInput) -> syn::Result<&Punctuated<Field, Token![,]>> {
    match &input.data {
        Data::Struct(data) => match &data.fields {
            Fields::Named(fields) => Ok(&fields.named),
            _ => Err(syn::Error::new_spanned(
                &input.ident,
                "`CloneWith` only supports structs with named fields",
            )),
        },
        Data::Enum(_) => Err(syn::Error::new_spanned(
            &input.ident,
            "`CloneWith` cannot be derived for enums, only for structs with named fields",
        )),
        Data::Union(_) => Err(syn::Error::new_spanned(
            &input.ident,
            "`CloneWith` cannot be derived for unions, only for structs with named fields",
        )),
    }
}

/// Decides how visible a generated setter is, given the field it sets.
///
/// TODO(you): this is the crate's encapsulation policy, and it is yours to set.
/// The current choice mirrors the field: a private field gets a private setter.
fn setter_visibility(field: &Field) -> Visibility {
    field.vis.clone()
}

fn expand(input: &DeriveInput) -> syn::Result<TokenStream2> {
    let options = parse_options(input)?;
    let fields = named_fields(input)?;

    let with_methods = expand_with_methods(input, fields);
    let patch = if options.patch {
        expand_patch(input, fields)?
    } else {
        TokenStream2::new()
    };

    Ok(quote! {
        #with_methods
        #patch
    })
}

/// `with_<field>(&self, value) -> Self` for every field.
fn expand_with_methods(input: &DeriveInput, fields: &Punctuated<Field, Token![,]>) -> TokenStream2 {
    let name = &input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();

    let methods = fields.iter().map(|field| {
        let ident = field.ident.as_ref().expect("named field");
        let ty = &field.ty;
        let vis = setter_visibility(field);
        // `unraw` turns `r#type` into `type`, so the method is `with_type`.
        let method = format_ident!("with_{}", ident.unraw(), span = ident.span());
        let doc = format!(
            "Returns a clone of `self` with `{}` replaced by `value`.",
            ident.unraw()
        );

        quote! {
            #[doc = #doc]
            #[must_use = "this returns a modified clone and leaves the original unchanged"]
            #vis fn #method(&self, value: #ty) -> Self
            where
                Self: ::core::clone::Clone,
            {
                let mut new = ::core::clone::Clone::clone(self);
                new.#ident = value;
                new
            }
        }
    });

    quote! {
        #[allow(dead_code)]
        impl #impl_generics #name #ty_generics #where_clause {
            #(#methods)*
        }
    }
}

/// The `<Name>Patch` struct, its setters and `build`, plus `with()` on the struct.
fn expand_patch(
    input: &DeriveInput,
    fields: &Punctuated<Field, Token![,]>,
) -> syn::Result<TokenStream2> {
    let name = &input.ident;
    let vis = &input.vis;
    let patch = format_ident!("{}Patch", name);

    if let Some(clash) = fields
        .iter()
        .filter_map(|field| field.ident.as_ref())
        .find(|ident| ident.unraw() == "build")
    {
        return Err(syn::Error::new_spanned(
            clash,
            "a field named `build` clashes with the patch builder's `build` method; \
             add `#[clone_with(no_patch)]` to the struct to turn the patch builder off",
        ));
    }

    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();

    // The patch borrows the original, so it takes one extra lifetime up front.
    let mut patch_generics = input.generics.clone();
    patch_generics
        .params
        .insert(0, parse_quote!('__clone_with));
    let (patch_impl_generics, patch_ty_generics, patch_where_clause) =
        patch_generics.split_for_impl();

    // `<'_, 'a, T, N>`: the struct's own parameters behind an elided borrow.
    let own_args = input.generics.params.iter().map(|param| match param {
        GenericParam::Lifetime(param) => {
            let lifetime = &param.lifetime;
            quote!(#lifetime)
        }
        GenericParam::Type(param) => {
            let ident = &param.ident;
            quote!(#ident)
        }
        GenericParam::Const(param) => {
            let ident = &param.ident;
            quote!(#ident)
        }
    });

    let idents: Vec<&Ident> = fields
        .iter()
        .map(|field| field.ident.as_ref().expect("named field"))
        .collect();
    let types: Vec<_> = fields.iter().map(|field| &field.ty).collect();
    // Spanned at each field's type, so a non-`Clone` field is what the error points at.
    let clone_bounds = types
        .iter()
        .map(|ty| quote_spanned!(ty.span()=> #ty: ::core::clone::Clone));

    let setters = fields.iter().map(|field| {
        let ident = field.ident.as_ref().expect("named field");
        let ty = &field.ty;
        let vis = setter_visibility(field);
        let doc = format!("Replaces `{}` in the value being built.", ident.unraw());

        quote! {
            #[doc = #doc]
            #vis fn #ident(mut self, value: #ty) -> Self {
                self.#ident = ::core::option::Option::Some(value);
                self
            }
        }
    });

    let struct_doc = format!(
        "A pending set of field changes for [`{name}`], created by [`{name}::with`].\n\n\
         Nothing is cloned until [`build`](Self::build) is called."
    );
    let with_doc = format!(
        "Starts a [`{patch}`]: set any number of fields, then call `build()`.\n\n\
         Fields that are replaced are never cloned; the rest are cloned once."
    );

    Ok(quote! {
        #[doc = #struct_doc]
        #[must_use = "a patch does nothing until `.build()` is called"]
        #vis struct #patch #patch_impl_generics #patch_where_clause {
            __clone_with_base: &'__clone_with #name #ty_generics,
            #(#idents: ::core::option::Option<#types>,)*
        }

        #[allow(dead_code)]
        impl #impl_generics #name #ty_generics #where_clause {
            #[doc = #with_doc]
            #vis fn with(&self) -> #patch<'_, #(#own_args),*> {
                #patch {
                    __clone_with_base: self,
                    #(#idents: ::core::option::Option::None,)*
                }
            }
        }

        #[allow(dead_code, private_bounds, clippy::wrong_self_convention)]
        impl #patch_impl_generics #patch #patch_ty_generics #patch_where_clause {
            #(#setters)*

            /// Builds the new value, cloning only the fields that were not replaced.
            #[must_use = "this returns the new value and leaves the original unchanged"]
            #vis fn build(self) -> #name #ty_generics
            where
                #(#clone_bounds,)*
            {
                let base = self.__clone_with_base;
                #name {
                    #(
                        #idents: match self.#idents {
                            ::core::option::Option::Some(value) => value,
                            ::core::option::Option::None => {
                                ::core::clone::Clone::clone(&base.#idents)
                            }
                        },
                    )*
                }
            }
        }
    })
}
