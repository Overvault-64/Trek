//! Apple's Contacts, read: looked up by name, number or address, never listed whole.

use super::{ns, status, words};
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{Bool, ProtocolObject};
use objc2_contacts::{
    CNContact, CNContactEmailAddressesKey, CNContactFamilyNameKey, CNContactGivenNameKey,
    CNContactMiddleNameKey, CNContactNicknameKey, CNContactOrganizationNameKey,
    CNContactPhoneNumbersKey, CNContactStore, CNEntityType, CNKeyDescriptor, CNLabeledValue,
    CNPhoneNumber,
};
use objc2_foundation::{NSArray, NSError, NSPredicate, NSString};
use std::sync::mpsc;
use std::time::Duration;
use trek_apple::{Failure, MOST, Permission, Person};

pub fn permission() -> Permission {
    // SAFETY: reads the status; asks nothing.
    status(unsafe { CNContactStore::authorizationStatusForEntityType(CNEntityType::Contacts) }.0)
}

pub fn ask(most: Duration) {
    let (tx, rx) = mpsc::channel();
    // SAFETY: the store and the block outlive the call; the answer is waited for.
    unsafe {
        let store = CNContactStore::new();
        store.requestAccessForEntityType_completionHandler(
            CNEntityType::Contacts,
            &RcBlock::new(move |_: Bool, _: *mut NSError| {
                let _ = tx.send(());
            }),
        );
        let _ = rx.recv_timeout(most);
    }
}

pub fn find(query: &str) -> Result<Vec<Person>, Failure> {
    let query = query.trim();
    if query.chars().count() < 2 {
        return Ok(vec![]);
    }
    let mut found = matching(&predicate(query))?;
    // Part of a number or an address isn't a name: the name search finds nothing then.
    if found.is_empty() && trek_apple::address(query).is_some() {
        found = who_has(query)?;
    }
    found.truncate(MOST);
    Ok(found)
}

fn predicate(name: &str) -> Retained<NSPredicate> {
    // SAFETY: a live string.
    unsafe { CNContact::predicateForContactsMatchingName(&ns(name)) }
}

pub fn who_has(address: &str) -> Result<Vec<Person>, Failure> {
    // SAFETY: live strings.
    let predicate = unsafe {
        match address.contains('@') {
            true => CNContact::predicateForContactsMatchingEmailAddress(&ns(address)),
            false => match CNPhoneNumber::phoneNumberWithStringValue(&ns(address)) {
                Some(number) => CNContact::predicateForContactsMatchingPhoneNumber(&number),
                None => return Ok(vec![]),
            },
        }
    };
    matching(&predicate)
}

fn matching(predicate: &NSPredicate) -> Result<Vec<Person>, Failure> {
    // SAFETY: constants of Contacts.framework's, and keys fetched before they're read below.
    unsafe {
        let keys: Vec<&ProtocolObject<dyn CNKeyDescriptor>> = [
            CNContactGivenNameKey,
            CNContactMiddleNameKey,
            CNContactFamilyNameKey,
            CNContactNicknameKey,
            CNContactOrganizationNameKey,
            CNContactPhoneNumbersKey,
            CNContactEmailAddressesKey,
        ]
        .into_iter()
        .map(ProtocolObject::from_ref)
        .collect();
        let found = CNContactStore::new()
            .unifiedContactsMatchingPredicate_keysToFetch_error(
                predicate,
                &NSArray::from_slice(&keys),
            )
            .map_err(|e| Failure::Other(e.localizedDescription().to_string()))?;
        Ok(found.iter().take(MOST).map(|c| person(&c)).collect())
    }
}

fn person(c: &CNContact) -> Person {
    // SAFETY: every key read here was fetched.
    unsafe {
        let parts = [c.givenName(), c.middleName(), c.familyName()];
        let mut name = parts
            .iter()
            .map(|p| p.to_string())
            .filter(|p| !p.trim().is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        let organization = c.organizationName().to_string();
        if name.is_empty() {
            name = Some(c.nickname().to_string())
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| organization.clone());
        }
        Person {
            name,
            organization,
            phones: c
                .phoneNumbers()
                .iter()
                .map(|v| (label(v.label()), v.value().stringValue().to_string()))
                .collect(),
            emails: c
                .emailAddresses()
                .iter()
                .map(|v| (label(v.label()), v.value().to_string()))
                .collect(),
        }
    }
}

/// "mobile" for `_$!<Mobile>!$_`.
fn label(raw: Option<Retained<NSString>>) -> String {
    let Some(raw) = raw else {
        return String::new();
    };
    // SAFETY: a live string.
    words(Some(unsafe {
        CNLabeledValue::<NSString>::localizedStringForLabel(&raw)
    }))
}
